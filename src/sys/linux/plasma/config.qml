/*
    The page that "Configure Desktop and Wallpaper" shows for the PC Aquarium wallpaper type.
    There is nothing to set here: the page only says what this type is.
*/
import QtQuick 2.5
import QtQuick.Controls 2.5 as QQC2
import QtQuick.Layouts 1.1
import org.kde.kirigami 2.5 as Kirigami

Kirigami.FormLayout {
    id: root
    twinFormLayouts: parentLayout

    property alias formLayout: root
    readonly property bool turkish: Qt.locale().name.substring(0, 2) === "tr"

    QQC2.Label {
        Layout.fillWidth: true
        Layout.maximumWidth: Kirigami.Units.gridUnit * 22
        wrapMode: Text.WordWrap
        text: root.turkish
            ? "Bu duvar kâğıdı türü PC Aquarium uygulamasına aittir. Uygulama duvar kâğıdı olarak çalışırken masaüstünü kendisi bu türe çevirir, çıkarken eskisine döndürür. Akvaryum çalışmıyorsa burada başka bir tür seçin."
            : "This wallpaper type belongs to the PC Aquarium app. While the app runs as a wallpaper it switches the desktop to this type by itself, and switches back when it stops. If the aquarium is not running, choose another type here."
    }
}
