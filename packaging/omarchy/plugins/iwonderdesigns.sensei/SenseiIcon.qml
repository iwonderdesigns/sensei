import QtQuick
import QtQuick.Shapes

// The Sensei teacher mark from design/sensei/teacher.svg, drawn directly in
// the active theme color. Keeping it as vector paths avoids icon caches and
// makes the bar and popup use exactly the same silhouette.
Item {
  id: root

  property color color: "white"
  property real size: 16

  implicitWidth: size
  implicitHeight: size
  width: size
  height: size

  Shape {
    width: 100
    height: 100
    scale: root.size / 100
    transformOrigin: Item.TopLeft
    antialiasing: true

    ShapePath {
      fillColor: root.color
      strokeColor: "transparent"
      strokeWidth: 0

      PathSvg {
        path: "M6 39 44 10Q50 5 56 10L94 39Q98 43 92 43H8Q2 43 6 39Z"
      }
      PathSvg {
        path: "M20 64Q31 71 43 62Q50 57 57 62Q69 71 80 64Q74 85 50 96Q26 85 20 64Z"
      }
      PathSvg {
        path: "M27.5 55a5.5 5.5 0 1 0 11 0a5.5 5.5 0 1 0-11 0Z"
      }
      PathSvg {
        path: "M61.5 55a5.5 5.5 0 1 0 11 0a5.5 5.5 0 1 0-11 0Z"
      }
    }
  }
}