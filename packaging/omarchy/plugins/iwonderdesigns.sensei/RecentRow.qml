import QtQuick
import qs.Commons
import qs.Ui

Item {
  id: root

  property string title: ""
  property string subtitle: ""
  property string trailing: ""
  property string target: ""
  signal activated(string target)
  property color foreground: Commons.Color.popups.text
  readonly property color dim: Qt.darker(foreground, 1.45)

  implicitHeight: Math.max(Style.space(34), labels.implicitHeight + Style.space(8))

  Rectangle {
    anchors.fill: parent
    radius: Style.space(4)
    color: root.foreground
    opacity: mouse.pressed ? 0.16 : mouse.containsMouse ? 0.09 : 0
  }

  MouseArea {
    id: mouse
    anchors.fill: parent
    enabled: /^(recording:[1-9][0-9]{0,18}|note:[0-9a-f]{32}:[0-9a-f]{32})$/.test(root.target)
    hoverEnabled: true
    cursorShape: Qt.PointingHandCursor
    onClicked: root.activated(root.target)
  }

  Row {
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.verticalCenter: parent.verticalCenter
    spacing: Style.space(8)

    Column {
      id: labels
      width: parent.width - trailingText.width - (trailingText.visible ? parent.spacing : 0)
      spacing: Style.space(1)

      PlainText {
        width: parent.width
        text: root.title
        color: root.foreground
        font.family: Style.font.family
        font.pixelSize: Style.font.bodySmall
        elide: Text.ElideRight
      }

      PlainText {
        width: parent.width
        visible: text !== ""
        text: root.subtitle
        color: root.dim
        font.family: Style.font.family
        font.pixelSize: Style.font.caption
        elide: Text.ElideRight
      }
    }

    PlainText {
      id: trailingText
      visible: text !== ""
      width: Math.min(implicitWidth, Style.space(84))
      text: root.trailing
      color: root.dim
      font.family: Style.font.family
      font.pixelSize: Style.font.caption
      elide: Text.ElideRight
    }
  }
}
