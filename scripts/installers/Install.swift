// A small installer app: it copies the module from its own bundle into Dutchman's per-user
// modules folder and says what to do next.
import AppKit
import Foundation

let program = "dutchman-electronics"
let title = "Install Dutchman Electronics"
let download = "https://github.com/dutchman-cad/dutchman/releases"
let arguments = CommandLine.arguments
// CI calls this same entry point on the mounted image, without dialogs.
let testing = arguments.count == 3 && arguments[1] == "--modules-dir"
let german = !testing && (Locale.preferredLanguages.first ?? "").hasPrefix("de")

func text(_ english: String, _ deutsch: String) -> String {
    return german ? deutsch : english
}

struct Failure: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}

// The same folder Dutchman looks in.
func modulesFolder() -> URL {
    if testing {
        return URL(fileURLWithPath: arguments[2], isDirectory: true)
    }
    if let user = ProcessInfo.processInfo.environment["DUTCHMAN_USER_DIR"], user.hasPrefix("/") {
        return URL(fileURLWithPath: user, isDirectory: true).appendingPathComponent("modules", isDirectory: true)
    }
    return FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent("Library/Application Support/Dutchman/modules", isDirectory: true)
}

// Copy beside the target, check that copy, then rename it over the old one. Any failure
// leaves the old copy as it was.
func install() throws -> (version: String, target: URL) {
    let manager = FileManager.default
    let folder = modulesFolder()
    let target = folder.appendingPathComponent(program)
    let temporary = folder.appendingPathComponent(".\(program).new-\(UUID().uuidString)")
    let helper = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/\(program)")
    guard manager.isExecutableFile(atPath: helper.path) else {
        throw Failure(text("The installer is incomplete. Download the disk image again.",
                           "Das Installationsprogramm ist unvollständig. Laden Sie das Disk-Image erneut herunter."))
    }
    func failure(_ reason: String) -> Failure {
        return Failure(text("We could not install \(target.path). An older copy there stays as it was.\n\n\(reason)\n\nClose Dutchman, check that you may change this folder, then open the installer again.",
                            "Wir konnten \(target.path) nicht installieren. Eine ältere Kopie dort bleibt unverändert.\n\n\(reason)\n\nSchließen Sie Dutchman, prüfen Sie, ob Sie diesen Ordner ändern dürfen, und öffnen Sie das Installationsprogramm erneut."))
    }
    defer { try? manager.removeItem(at: temporary) }
    do {
        try manager.createDirectory(at: folder, withIntermediateDirectories: true)
        try manager.copyItem(at: helper, to: temporary)
        try manager.setAttributes([.posixPermissions: 0o755], ofItemAtPath: temporary.path)
    } catch {
        throw failure(error.localizedDescription)
    }
    // Only this copy: the person has already allowed the installer to run.
    if removexattr(temporary.path, "com.apple.quarantine", 0) != 0 && errno != ENOATTR {
        throw failure(String(cString: strerror(errno)))
    }
    let task = Process()
    task.executableURL = temporary
    task.arguments = ["--version"]
    let pipe = Pipe()
    task.standardOutput = pipe
    task.standardError = pipe
    do {
        try task.run()
    } catch {
        throw failure(error.localizedDescription)
    }
    let data = pipe.fileHandleForReading.readDataToEndOfFile()
    task.waitUntilExit()
    let output = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
    guard task.terminationReason == .exit, task.terminationStatus == 0, output.hasPrefix(program + " ") else {
        throw failure(output)
    }
    guard rename(temporary.path, target.path) == 0 else {
        throw failure(String(cString: strerror(errno)))
    }
    return (String(output.dropFirst(program.count + 1)), target)
}

let app = NSApplication.shared
if !testing {
    app.setActivationPolicy(.regular)
    app.activate(ignoringOtherApps: true)
}

do {
    let result = try install()
    if testing {
        print("\(result.version) installed at \(result.target.path)")
    } else {
        let dutchman = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "io.github.dutchman-cad.dutchman")
        let alert = NSAlert()
        alert.messageText = text("Dutchman Electronics \(result.version) is installed",
                                 "Dutchman Electronics \(result.version) ist installiert")
        var message = text("Start Dutchman again, then open a circuit board file.",
                           "Starten Sie Dutchman neu und öffnen Sie eine Leiterplattendatei.")
        if dutchman == nil {
            message += text("\n\nYou also need the Dutchman app. Get it at \(download)",
                            "\n\nSie brauchen außerdem die App Dutchman. Herunterladen: \(download)")
        } else {
            alert.addButton(withTitle: text("Open Dutchman", "Dutchman öffnen"))
        }
        alert.informativeText = message
        alert.addButton(withTitle: "OK")
        if alert.runModal() == .alertFirstButtonReturn, let found = dutchman {
            NSWorkspace.shared.open(found)
        }
    }
} catch {
    if testing {
        FileHandle.standardError.write(Data((error.localizedDescription + "\n").utf8))
    } else {
        let alert = NSAlert()
        alert.messageText = text(title, "Dutchman Electronics installieren")
        alert.informativeText = error.localizedDescription
        alert.alertStyle = .critical
        alert.addButton(withTitle: "OK")
        alert.runModal()
    }
    exit(1)
}
