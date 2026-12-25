import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM

KCM.SimpleKCM {
    id: page

    property string cfg_face
    property alias cfg_followAccent: followAccent.checked
    property alias cfg_reduceMotion: reduceMotion.checked
    property string cfg_clockFont
    property string cfg_uiFont
    property alias cfg_showDate: showDate.checked
    property alias cfg_showPill: showPill.checked
    property alias cfg_showRail: showRail.checked
    property alias cfg_showCount: showCount.checked

    readonly property var families: [i18n("Default")].concat(Qt.fontFamilies())

    Kirigami.FormLayout {
        ButtonGroup { id: faceGroup }

        RadioButton {
            Kirigami.FormData.label: i18n("Face:")
            text: i18n("Night plum (dark)")
            checked: page.cfg_face === "walnut" || page.cfg_face === ""
            ButtonGroup.group: faceGroup
            onToggled: if (checked) page.cfg_face = "walnut"
        }
        RadioButton {
            text: i18n("Cream (light)")
            checked: page.cfg_face === "paper"
            ButtonGroup.group: faceGroup
            onToggled: if (checked) page.cfg_face = "paper"
        }
        RadioButton {
            text: i18n("Follow the colour scheme")
            checked: page.cfg_face === "scheme"
            ButtonGroup.group: faceGroup
            onToggled: if (checked) page.cfg_face = "scheme"
        }

        CheckBox {
            id: followAccent
            Kirigami.FormData.label: i18n("Accent:")
            text: i18n("Follow the Plasma accent colour")
        }
        CheckBox {
            id: reduceMotion
            Kirigami.FormData.label: i18n("Motion:")
            text: i18n("Reduce motion")
        }

        Item { Kirigami.FormData.isSection: true }

        ComboBox {
            Kirigami.FormData.label: i18n("Clock font:")
            Layout.preferredWidth: Kirigami.Units.gridUnit * 16
            model: page.families
            currentIndex: page.cfg_clockFont === "" ? 0 : Math.max(0, model.indexOf(page.cfg_clockFont))
            onActivated: index => page.cfg_clockFont = index === 0 ? "" : model[index]
        }
        Label {
            text: i18n("Default is Bricolage Grotesque, bundled with Thyme.")
            font: Kirigami.Theme.smallFont
            opacity: 0.8
        }
        ComboBox {
            Kirigami.FormData.label: i18n("Text font:")
            Layout.preferredWidth: Kirigami.Units.gridUnit * 16
            model: page.families
            currentIndex: page.cfg_uiFont === "" ? 0 : Math.max(0, model.indexOf(page.cfg_uiFont))
            onActivated: index => page.cfg_uiFont = index === 0 ? "" : model[index]
        }

        Item { Kirigami.FormData.isSection: true }

        CheckBox {
            id: showDate
            Kirigami.FormData.label: i18n("Horizontal panel:")
            text: i18n("Show the date")
        }
        CheckBox {
            id: showPill
            text: i18n("Show the next event and top task")
        }
        CheckBox {
            id: showRail
            Kirigami.FormData.label: i18n("Vertical panel:")
            text: i18n("Show the day rail")
        }
        CheckBox {
            id: showCount
            text: i18n("Show the task count")
        }
    }
}
