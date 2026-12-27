pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// A list of names with a field to add one, typed or picked. Names can come
// from other people (a shared project), so they are plain text.
ColumnLayout {
    id: list

    required property var names
    property var suggestions: []
    property string addText
    signal edited(var names)

    readonly property var offered: suggestions.filter(s => !names.some(n => n.toLowerCase() === s.toLowerCase()))

    function add(): void {
        const name = field.editText.trim();
        if (name.length === 0)
            return;
        if (!names.some(n => n.toLowerCase() === name.toLowerCase()))
            edited([...names, name]);
        field.editText = "";
    }

    spacing: Kirigami.Units.smallSpacing

    Repeater {
        // By number, so that a change doesn't rebuild every row.
        model: list.names.length

        RowLayout {
            id: row

            required property int index
            readonly property string name: list.names[index] ?? ""

            spacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 14
                text: row.name
                textFormat: Text.PlainText
                elide: Text.ElideRight
            }
            QQC2.ToolButton {
                icon.name: "edit-delete-remove"
                text: i18nc("@action:button %1 is a name in a list", "Remove %1", row.name)
                display: QQC2.AbstractButton.IconOnly
                onClicked: list.edited(list.names.filter((n, i) => i !== row.index))
            }
        }
    }

    RowLayout {
        spacing: Kirigami.Units.smallSpacing

        QQC2.ComboBox {
            id: field

            Layout.preferredWidth: Kirigami.Units.gridUnit * 14
            editable: true
            model: list.offered
            currentIndex: -1
            Accessible.name: list.addText
            // The style's own would show markup in a name, pictures included.
            delegate: QQC2.ItemDelegate {
                id: option

                required property int index
                required property string modelData

                width: ListView.view?.width ?? implicitWidth
                highlighted: field.highlightedIndex === index
                Accessible.name: modelData

                contentItem: QQC2.Label {
                    text: option.modelData
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                }
            }
            onAccepted: list.add()
            onActivated: list.add()
            onModelChanged: {
                currentIndex = -1;
                editText = "";
            }
        }
        QQC2.Button {
            icon.name: "list-add"
            text: list.addText
            enabled: field.editText.trim().length > 0
            onClicked: list.add()
        }
    }
}
