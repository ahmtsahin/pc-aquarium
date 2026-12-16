/*
    PC Aquarium as the wallpaper of KDE Plasma 5.

    While the aquarium runs, this wallpaper draws nothing: the app's window lies right under
    Plasma's desktop window and is seen through it, behind the icons. The window manager shows
    the aquarium's frames as they come, and Plasma has nothing to redraw for them. The app writes
    this file and the settings it reads.
*/
import QtQuick 2.5
import org.kde.plasma.core 2.0 as PlasmaCore

Rectangle {
    id: tank

    readonly property var cfg: wallpaper.configuration
    // The app changes this number every time it asks for this wallpaper.
    property int token: cfg.Token
    // Is the aquarium running? Without it there is only black to see through the desktop, so
    // the wallpaper is a plain colour then.
    property bool alive: false
    property int goneBack: 0
    // The two commands that are running now (see "ask").
    property string asking: ""
    property string waiting: ""

    color: alive ? "transparent" : "#06202b"

    onTokenChanged: ask()
    Component.onCompleted: {
        // A main.qml of an older version, if Plasma still has it in memory, paints a background.
        var frame = parent ? parent.parent : null;
        if (frame && frame.color !== undefined) {
            frame.color = "transparent";
        }
        ask();
    }

    // The app keeps a file locked for as long as it runs, and the system opens the lock however
    // the app ends. The first command tells at once whether the file is locked (exit code 9);
    // the second one ends when the lock opens.
    function flock(options) {
        return "flock " + options + "-s '" + String(cfg.Lock).replace(/'/g, "'\\''") + "' echo " + cfg.Token;
    }

    function ask() {
        goneBack = 0;
        grace.interval = 20000;
        grace.restart();
        asking = flock("-n -E 9 ");
        shell.connectSource(asking);
    }

    PlasmaCore.DataSource {
        id: shell
        engine: "executable"
        onNewData: {
            disconnectSource(sourceName);
            if (sourceName === tank.asking && data["exit code"] === 9) {
                tank.alive = true;
                grace.stop();
                tank.waiting = tank.flock("");
                connectSource(tank.waiting);
            } else if (sourceName === tank.waiting) {
                // The app puts the old wallpaper back before it opens the lock. This wallpaper
                // is still here, so the app was ended by force.
                tank.alive = false;
                grace.interval = 3000;
                grace.restart();
            }
        }
    }

    // Shown with no aquarium (it was ended by force, or the last session ended while it was the
    // wallpaper), this wallpaper asks Plasma to go back to the old one. An aquarium that starts
    // meanwhile makes a request of its own, which is left alone.
    Timer {
        id: grace
        repeat: true
        onTriggered: {
            if (tank.goneBack >= 3) {
                stop();
                return;
            }
            tank.goneBack += 1;
            shell.connectSource("@GO_BACK@".replace(/@TOKEN@/g, tank.token));
        }
    }
}
