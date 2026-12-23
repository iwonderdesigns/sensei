import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui

BarWidget {
  id: root
  moduleName: "iwonderdesigns.sensei"

  property bool popupOpen: false
  function close() { popupOpen = false }

  property string recordingState: "unknown"
  property bool available: false
  property bool connected: false
  property bool recordRequested: false
  property string statusError: ""
  property string actionError: ""
  property int elapsedSeconds: 0
  property int shownSeconds: 0
  property real elapsedSyncedAt: 0
  property int statusFailures: 0

  property string activeTab: "recordings"
  property var recordings: []
  property bool localLoading: false
  property bool localFailed: false
  property var notes: []
  property bool notesConfigured: false
  property bool notesLoading: false
  property bool notesFailed: false
  property int memoryCount: 0
  property string memoryUpdated: ""

  readonly property string senseiBin: Quickshell.env("SENSEI_BIN") || "sensei"
  readonly property bool captureActive: recordingState === "starting"
    || recordingState === "recording" || recordingState === "finalizing"
  readonly property string elapsedText: formatElapsed(shownSeconds)
  readonly property bool canToggle: !recordProcess.running && !recordRequested && (
    (recordingState === "idle" && available)
    || ((recordingState === "starting" || recordingState === "recording") && connected)
  )

  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight

  Commons.Translations {
    id: strings
    directory: Qt.resolvedUrl("i18n")
  }

  function formatElapsed(seconds) {
    var total = Math.max(0, Math.floor(Number(seconds) || 0))
    var hours = Math.floor(total / 3600)
    var minutes = Math.floor((total % 3600) / 60)
    var remainder = total % 60
    var mm = String(minutes).padStart(2, "0")
    var ss = String(remainder).padStart(2, "0")
    return hours > 0 ? hours + ":" + mm + ":" + ss : mm + ":" + ss
  }

  function statusTooltip() {
    if (recordingState === "recording") {
      return strings.t("bar.recording").arg(elapsedText)
    }
    if (recordingState === "starting") return strings.t("bar.starting")
    if (recordingState === "finalizing") return strings.t("bar.finalizing")
    if (recordingState === "unknown") return strings.t("bar.unknown")
    if (!available) return strings.t("bar.unavailable")
    return strings.t("bar.idle")
  }

  function applyStatus(line) {
    var value
    try {
      value = JSON.parse(line)
    } catch (error) {
      return
    }
    if (!value || typeof value.state !== "string") return

    var wasCapturing = captureActive
    var previousState = recordingState
    statusFailures = 0
    actionError = ""
    recordingState = value.state
    if (recordRequested && recordingState !== previousState) {
      recordRequested = false
      recordTimeout.stop()
    }
    available = value.available === true
    connected = value.connected === true
    statusError = typeof value.error === "string" ? value.error : ""
    if (typeof value.seconds === "number" && isFinite(value.seconds)) {
      elapsedSeconds = Math.max(0, Math.floor(value.seconds))
      shownSeconds = elapsedSeconds
      elapsedSyncedAt = Date.now()
    } else if (recordingState !== "recording") {
      elapsedSeconds = 0
      shownSeconds = 0
    }
    if (wasCapturing && recordingState === "idle" && popupOpen) refreshLocal()
  }

  function objectList(value) {
    if (!Array.isArray(value)) return []
    return value.filter(function(item) {
      return item && typeof item === "object"
    }).slice(0, 5)
  }

  function applyLocal(text) {
    var value
    try {
      value = JSON.parse(text)
    } catch (error) {
      localFailed = true
      return
    }
    if (!value || typeof value !== "object") {
      localFailed = true
      return
    }
    recordings = objectList(value.recordings)
    memoryCount = value.memories && typeof value.memories.count === "number"
      ? Math.max(0, Math.floor(value.memories.count)) : 0
    memoryUpdated = value.memories && typeof value.memories.updated_at === "string"
      ? value.memories.updated_at : ""
    localFailed = false
  }

  function applyNotes(text) {
    var value
    try {
      value = JSON.parse(text)
    } catch (error) {
      notesFailed = true
      return
    }
    if (!value || typeof value !== "object") {
      notesFailed = true
      return
    }
    notesConfigured = value.configured === true
    notes = objectList(value.notes)
    notesFailed = typeof value.error === "string"
  }

  function refreshLocal() {
    if (localProcess.running) return
    localLoading = true
    localFailed = false
    localProcess.running = true
  }

  function refreshNotes() {
    if (notesProcess.running) return
    notesLoading = true
    notesFailed = false
    notesProcess.running = true
  }

  function refreshRecent() {
    if (activeTab === "notes") refreshNotes()
    else refreshLocal()
  }

  function runCompanion(action, target) {
    if (commandProcess.running) return
    popupOpen = false
    var args = [senseiBin, "companion", action]
    if (target) args.push(target)
    commandProcess.command = args
    commandProcess.running = true
  }

  function toggleRecording() {
    if (!canToggle || recordProcess.running) return
    actionError = ""
    recordRequested = true
    recordTimeout.restart()
    recordProcess.command = [senseiBin, "companion", "record"]
    recordProcess.running = true
  }

  onPopupOpenChanged: {
    if (!popupOpen) return
    refreshLocal()
    if (activeTab === "notes") refreshNotes()
  }

  Timer {
    interval: 1000
    repeat: true
    running: root.recordingState === "recording"
    onTriggered: {
      root.shownSeconds = root.elapsedSeconds
        + Math.floor((Date.now() - root.elapsedSyncedAt) / 1000)
    }
  }

  Process {
    id: statusProcess
    command: [root.senseiBin, "server", "panel", "status"]
    stdout: SplitParser {
      onRead: function(line) { root.applyStatus(line) }
    }
    onExited: function(exitCode) {
      root.recordingState = "unknown"
      root.connected = false
      root.statusFailures += 1
      statusRestart.interval = Math.min(30000, 1000 * Math.pow(2, Math.min(root.statusFailures, 5)))
      statusRestart.restart()
    }
  }

  Timer {
    id: statusRestart
    interval: 2000
    repeat: false
    onTriggered: if (!statusProcess.running) statusProcess.running = true
  }

  Process {
    id: localProcess
    command: [root.senseiBin, "server", "panel", "recent"]
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: root.applyLocal(text)
    }
    onExited: function(exitCode) {
      root.localLoading = false
      if (exitCode !== 0 && root.recordings.length === 0) root.localFailed = true
    }
  }

  Process {
    id: notesProcess
    command: [root.senseiBin, "server", "panel", "notes"]
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: root.applyNotes(text)
    }
    onExited: function(exitCode) {
      root.notesLoading = false
      if (exitCode !== 0) root.notesFailed = true
    }
  }

  Process {
    id: recordProcess
    onExited: function(exitCode) {
      if (exitCode !== 0) {
        root.recordRequested = false
        recordTimeout.stop()
        root.actionError = strings.t("panel.actionFailed")
      }
    }
  }

  Timer {
    id: recordTimeout
    interval: 15000
    repeat: false
    onTriggered: {
      root.recordRequested = false
      root.actionError = strings.t("panel.actionFailed")
    }
  }

  Process {
    id: commandProcess
  }

  BarIconButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    iconComponent: Component {
      Item {
        SenseiIcon {
          anchors.centerIn: parent
          size: button.iconSize
          color: button.active && button.useActiveColor ? button.activeColor : button.foreground
        }
      }
    }
    labelText: root.recordingState === "recording" ? root.elapsedText
      : root.recordingState === "starting" ? "…" : ""
    active: root.captureActive
    tooltipText: root.statusTooltip()

    onPressed: function(mouseButton) {
      if (mouseButton === Qt.LeftButton) root.popupOpen = !root.popupOpen
    }
  }

  SenseiPanel {
    id: panel
    anchorItem: button
    bar: root.bar
    owner: root
    open: root.popupOpen
    recordingState: root.recordingState
    available: root.available
    connected: root.connected
    statusError: root.statusError !== "" ? root.statusError : root.actionError
    elapsedText: root.elapsedText
    canToggle: root.canToggle
    recordBusy: recordProcess.running || root.recordRequested
    activeTab: root.activeTab
    recordings: root.recordings
    localLoading: root.localLoading
    localFailed: root.localFailed
    notes: root.notes
    notesConfigured: root.notesConfigured
    notesLoading: root.notesLoading
    notesFailed: root.notesFailed
    memoryCount: root.memoryCount
    memoryUpdated: root.memoryUpdated

    onToggleRecording: root.toggleRecording()
    onAddNote: root.runCompanion("note")
    onAddMemory: root.runCompanion("memory")
    onOpenSensei: root.runCompanion("show")
    onOpenRecent: function(target) { root.runCompanion("select", target) }
    onRefreshRequested: root.refreshRecent()
    onShowRecordings: {
      root.activeTab = "recordings"
      root.refreshLocal()
    }
    onShowNotes: {
      root.activeTab = "notes"
      root.refreshNotes()
    }
    onShowMemories: root.activeTab = "memories"
  }

  Component.onCompleted: statusProcess.running = true
}
