// Settings page for the Thyme lock-screen wallpaper. It runs in System Settings
// (Screen Locking), never in the greeter, so it may use controls.
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.FormLayout {
    id: root
    twinFormLayouts: parentLayout

    property alias formLayout: root
    property string cfg_PrimaryOutput
    property int cfg_DriftInterval
    property string cfg_MoveStyle
    property alias cfg_PromptFade: promptFade.checked

    QQC2.ComboBox {
        id: output
        Kirigami.FormData.label: qsTr("Today shows on:")
        readonly property var names: {
            const list = [""]
            for (const s of Qt.application.screens)
                list.push(s.name)
            if (root.cfg_PrimaryOutput && list.indexOf(root.cfg_PrimaryOutput) < 0)
                list.push(root.cfg_PrimaryOutput)
            return list
        }
        model: names.map(n => n === "" ? qsTr("Leftmost screen (automatic)") : n)
        currentIndex: Math.max(0, names.indexOf(root.cfg_PrimaryOutput))
        onActivated: index => root.cfg_PrimaryOutput = names[index]
    }

    QQC2.Label {
        Layout.maximumWidth: Kirigami.Units.gridUnit * 22
        wrapMode: Text.Wrap
        font: Kirigami.Theme.smallFont
        text: qsTr("The other screens show Ahead. The two swap every hour; a single screen alternates.")
    }

    QQC2.ComboBox {
        id: drift
        Kirigami.FormData.label: qsTr("Move the layout every:")
        readonly property var values: [0, 30, 60, 120, 300, 600, 900]
        model: [qsTr("Thyme's setting (2 min)"), qsTr("30 seconds"), qsTr("1 minute"), qsTr("2 minutes"),
                qsTr("5 minutes"), qsTr("10 minutes"), qsTr("15 minutes")]
        currentIndex: Math.max(0, values.indexOf(root.cfg_DriftInterval))
        onActivated: index => root.cfg_DriftInterval = values[index]
    }

    QQC2.ComboBox {
        id: style
        Kirigami.FormData.label: qsTr("Movement:")
        readonly property var values: ["", "glide", "fade"]
        model: [qsTr("Thyme's setting"), qsTr("Glide"), qsTr("Fade")]
        currentIndex: Math.max(0, values.indexOf(root.cfg_MoveStyle))
        onActivated: index => root.cfg_MoveStyle = values[index]
    }

    QQC2.CheckBox {
        id: promptFade
        Kirigami.FormData.label: qsTr("Password prompt:")
        text: qsTr("Fade Thyme out while the prompt is up")
    }
}
