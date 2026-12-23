import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

PopupCard {
  id: root

  property string recordingState: "unknown"
  property bool available: false
  property bool connected: false
  property string statusError: ""
  property string elapsedText: "00:00"
  property bool canToggle: false
  property bool recordBusy: false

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

  signal toggleRecording()
  signal addNote()
  signal addMemory()
  signal openSensei()
  signal openRecent(string target)
  signal showRecordings()
  signal showNotes()
  signal showMemories()
  signal refreshRequested()

  readonly property color ink: bar ? bar.foreground : Commons.Color.popups.text
  readonly property color dim: Qt.darker(ink, 1.45)
  readonly property color urgent: bar ? bar.urgent : Commons.Color.urgent

  contentWidth: root.fittedContentWidth(Style.space(360))
  contentHeight: root.fittedContentHeight(column.implicitHeight)

  function stateLabel() {
    if (recordingState === "recording") return strings.t("panel.recording")
    if (recordingState === "starting") return strings.t("panel.starting")
    if (recordingState === "finalizing") return strings.t("panel.finalizing")
    if (recordingState === "unknown") return strings.t("panel.unknown")
    if (!available) return strings.t("panel.unavailable")
    return strings.t("panel.idle")
  }

  function recordLabel() {
    if (recordBusy) return strings.t("panel.working")
    if (recordingState === "finalizing") return strings.t("panel.saving")
    if (recordingState === "recording" || recordingState === "starting") {
      return strings.t("panel.stop")
    }
    return strings.t("panel.start")
  }

  function stateColor() {
    if (recordingState === "recording" || recordingState === "starting") return urgent
    if (recordingState === "finalizing") return Commons.Color.accent
    if (recordingState === "unknown") return dim
    return ink
  }

  function formatDuration(seconds) {
    var total = Math.max(0, Math.floor(Number(seconds) || 0))
    var minutes = Math.floor(total / 60)
    var remainder = total % 60
    return String(minutes).padStart(2, "0") + ":" + String(remainder).padStart(2, "0")
  }

  function formatDate(value) {
    if (!value) return ""
    var date = new Date(value)
    if (isNaN(date.getTime())) return ""
    return date.toLocaleString(Qt.locale(Commons.I18n.formatLocale), "MMM d · HH:mm")
  }

  function recordingMark(item) {
    if (!item) return ""
    if (item.missing) return strings.t("panel.missing")
    if (item.status === "partial") return strings.t("panel.partial")
    if (item.summary) return strings.t("panel.summarized")
    if (item.transcript) return strings.t("panel.transcribed")
    return ""
  }

  Column {
    id: column
    width: parent.width
    spacing: Style.space(10)

    Commons.Translations {
      id: strings
      directory: Qt.resolvedUrl("i18n")
    }

    Row {
      width: parent.width
      spacing: Style.space(8)

      SenseiIcon {
        size: Style.font.iconLarge
        color: root.ink
      }

      PlainText {
        text: strings.t("panel.title")
        color: root.ink
        font.family: Style.font.family
        font.pixelSize: Style.font.subtitle
        font.bold: true
      }
    }

    BorderSurface {
      width: parent.width
      implicitHeight: statusColumn.implicitHeight + Style.space(20)
      radius: Style.cornerRadius
      color: Style.normalFillFor(root.ink, Commons.Color.accent)
      borderSpec: Border.controlSpec("normal", root.ink, Commons.Color.accent)

      Column {
        id: statusColumn
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: Style.space(10)
        anchors.rightMargin: Style.space(10)
        spacing: Style.space(8)

        Row {
          width: parent.width
          spacing: Style.space(8)

          PlainText {
            id: statusDot
            text: "●"
            color: root.stateColor()
            font.family: Style.font.family
            font.pixelSize: Style.font.bodySmall
          }

          PlainText {
            id: stateText
            text: root.stateLabel()
            color: root.ink
            font.family: Style.font.family
            font.pixelSize: Style.font.body
            font.bold: true
          }

          Item {
            width: Math.max(0, parent.width - statusDot.width - stateText.width
              - (elapsed.visible ? elapsed.width + parent.spacing : 0) - parent.spacing * 2)
            height: 1
          }

          PlainText {
            id: elapsed
            visible: root.recordingState === "recording" || root.recordingState === "starting"
            text: root.elapsedText
            color: root.dim
            font.family: Style.font.family
            font.pixelSize: Style.font.bodySmall
          }
        }

        PlainText {
          id: statusText
          visible: text !== ""
          width: parent.width
          text: root.statusError
          color: root.dim
          font.family: Style.font.family
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
        }

        Button {
          text: root.recordLabel()
          iconText: root.recordingState === "recording" || root.recordingState === "starting" ? "󰓛" : "󰐊"
          foreground: root.ink
          accent: root.urgent
          enabled: root.canToggle
          opacity: enabled ? 1 : 0.5
          focusable: true
          onClicked: root.toggleRecording()
        }
      }
    }

    Row {
      spacing: Style.space(6)

      Button {
        text: strings.t("panel.addNote")
        iconText: "󰏫"
        foreground: root.ink
        focusable: true
        onClicked: root.addNote()
      }

      Button {
        text: strings.t("panel.addMemory")
        iconText: "󰧑"
        foreground: root.ink
        focusable: true
        onClicked: root.addMemory()
      }
    }

    PanelSeparator {
      width: parent.width
      foreground: root.ink
    }

    Row {
      width: parent.width
      spacing: Style.space(6)

      PlainText {
        id: recentLabel
        text: strings.t("panel.recent")
        color: root.ink
        font.family: Style.font.family
        font.pixelSize: Style.font.bodySmall
        font.bold: true
      }

      Item { width: Math.max(0, parent.width - refresh.width - recentLabel.width - parent.spacing * 2); height: 1 }

      PanelActionButton {
        id: refresh
        iconText: "󰑐"
        tooltipText: strings.t("panel.refresh")
        foreground: root.ink
        onClicked: root.refreshRequested()
      }
    }

    Row {
      spacing: Style.space(4)

      Repeater {
        model: [
          { "id": "recordings", "label": strings.t("panel.recordings") },
          { "id": "notes", "label": strings.t("panel.notes") },
          { "id": "memories", "label": strings.t("panel.memories") }
        ]

        Button {
          required property var modelData
          text: modelData.label
          selected: root.activeTab === modelData.id
          foreground: root.ink
          fontSize: Style.font.caption
          focusable: true
          onClicked: {
            if (modelData.id === "notes") root.showNotes()
            else if (modelData.id === "memories") root.showMemories()
            else root.showRecordings()
          }
        }
      }
    }

    Column {
      width: parent.width
      spacing: Style.space(2)
      visible: root.activeTab === "recordings"

      Repeater {
        model: root.recordings

        RecentRow {
          required property var modelData
          width: parent.width
          title: modelData.name
          target: modelData.target || ""
          onActivated: function(target) { root.openRecent(target) }
          subtitle: root.formatDate(modelData.date)
          trailing: root.recordingMark(modelData)
          foreground: root.ink
        }
      }

      PlainText {
        visible: root.recordings.length === 0
        width: parent.width
        text: root.localLoading ? strings.t("panel.loading")
          : root.localFailed ? strings.t("panel.recentUnavailable")
          : strings.t("panel.noRecordings")
        color: root.dim
        font.family: Style.font.family
        font.pixelSize: Style.font.bodySmall
        wrapMode: Text.WordWrap
      }
    }

    Column {
      width: parent.width
      spacing: Style.space(2)
      visible: root.activeTab === "notes"

      Repeater {
        model: root.notes

        RecentRow {
          required property var modelData
          width: parent.width
          title: modelData.title
          target: modelData.target || ""
          onActivated: function(target) { root.openRecent(target) }
          subtitle: root.formatDate(modelData.date)
          foreground: root.ink
        }
      }

      PlainText {
        visible: root.notes.length === 0
        width: parent.width
        text: root.notesLoading ? strings.t("panel.loading")
          : !root.notesConfigured ? strings.t("panel.notesNotConfigured")
          : root.notesFailed ? strings.t("panel.notesUnavailable")
          : strings.t("panel.noNotes")
        color: root.dim
        font.family: Style.font.family
        font.pixelSize: Style.font.bodySmall
        wrapMode: Text.WordWrap
      }
    }

    Column {
      width: parent.width
      spacing: Style.space(6)
      visible: root.activeTab === "memories"

      PlainText {
        width: parent.width
        text: root.memoryCount === 0 ? strings.t("panel.noMemories")
          : strings.tn("panel.memoryCount", root.memoryCount)
            .arg(Commons.I18n.formatNumber(root.memoryCount))
        color: root.ink
        font.family: Style.font.family
        font.pixelSize: Style.font.body
        wrapMode: Text.WordWrap
      }

      PlainText {
        visible: root.memoryUpdated !== ""
        width: parent.width
        text: strings.t("panel.memoryUpdated").arg(root.formatDate(root.memoryUpdated))
        color: root.dim
        font.family: Style.font.family
        font.pixelSize: Style.font.bodySmall
        wrapMode: Text.WordWrap
      }

      PlainText {
        width: parent.width
        text: strings.t("panel.memoryPrivacy")
        color: root.dim
        font.family: Style.font.family
        font.pixelSize: Style.font.caption
        wrapMode: Text.WordWrap
      }
    }

    Button {
      text: strings.t("panel.open")
      iconText: "󰌑"
      foreground: root.ink
      focusable: true
      onClicked: root.openSensei()
    }
  }
}
