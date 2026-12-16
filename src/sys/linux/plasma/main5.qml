/*
    PC Aquarium as a wallpaper type of KDE Plasma 5.

    The PC Aquarium app writes these files and switches the desktop to this wallpaper type while
    it runs as a wallpaper; it switches back when it stops. The work is done by the file named in
    the "Body" setting, which the app writes next to this one. A new version of the app brings a
    new file, so Plasma uses it without having to be restarted.
*/
import QtQuick 2.5

Item {
    Loader {
        anchors.fill: parent
        source: /^tank-[0-9a-f]+\.qml$/.test(wallpaper.configuration.Body) ? wallpaper.configuration.Body : ""
    }
}
