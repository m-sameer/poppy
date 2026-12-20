import Carbon
import Foundation

/// Global hotkey descriptor (default: `⌘⇧D`, `SPEC.md §8.1`).
public struct HotkeyCombo: Equatable, Sendable {
    public let keyCode: UInt32
    public let carbonModifiers: UInt32
    public let displayString: String

    public init(keyCode: UInt32, carbonModifiers: UInt32, displayString: String) {
        self.keyCode = keyCode
        self.carbonModifiers = carbonModifiers
        self.displayString = displayString
    }

    public static let defaultLookup = HotkeyCombo(
        keyCode: UInt32(kVK_ANSI_D),
        carbonModifiers: UInt32(cmdKey | shiftKey),
        displayString: "⌘⇧D"
    )

    public static let presets: [HotkeyCombo] = [
        .defaultLookup,
        HotkeyCombo(
            keyCode: UInt32(kVK_ANSI_P),
            carbonModifiers: UInt32(cmdKey | shiftKey),
            displayString: "⌘⇧P"
        ),
        HotkeyCombo(
            keyCode: UInt32(kVK_ANSI_L),
            carbonModifiers: UInt32(cmdKey | optionKey),
            displayString: "⌘⌥L"
        ),
    ]
}

/// Registers a system-wide macOS hotkey using Carbon `RegisterEventHotKey`,
/// which requires zero Input Monitoring permission (`SPEC.md §8.1`).
public final class HotkeyManager {
    private static let signature: OSType = 0x504F_5059 // "POPY"
    private static let hotKeyIdValue: UInt32 = 1

    private var eventHandlerRef: EventHandlerRef?
    private var hotKeyRef: EventHotKeyRef?
    private var handler: (() -> Void)?
    public private(set) var activeCombo: HotkeyCombo?

    public init() {}

    deinit {
        unregister()
    }

    @discardableResult
    public func register(combo: HotkeyCombo = .defaultLookup, onTrigger: @escaping () -> Void) -> Bool {
        unregister()
        self.handler = onTrigger

        var eventSpec = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )

        let selfPtr = Unmanaged.passUnretained(self).toOpaque()
        let installStatus = InstallEventHandler(
            GetApplicationEventTarget(),
            { _, eventRef, userData -> OSStatus in
                guard let userData, let eventRef else { return noErr }
                var hotKeyID = EventHotKeyID()
                let status = GetEventParameter(
                    eventRef,
                    EventParamName(kEventParamDirectObject),
                    EventParamType(typeEventHotKeyID),
                    nil,
                    MemoryLayout<EventHotKeyID>.size,
                    nil,
                    &hotKeyID
                )
                if status == noErr, hotKeyID.signature == HotkeyManager.signature {
                    let manager = Unmanaged<HotkeyManager>.fromOpaque(userData).takeUnretainedValue()
                    DispatchQueue.main.async {
                        manager.handler?()
                    }
                }
                return noErr
            },
            1,
            &eventSpec,
            selfPtr,
            &eventHandlerRef
        )

        guard installStatus == noErr else {
            return false
        }

        let hotKeyID = EventHotKeyID(signature: Self.signature, id: Self.hotKeyIdValue)
        let regStatus = RegisterEventHotKey(
            combo.keyCode,
            combo.carbonModifiers,
            hotKeyID,
            GetApplicationEventTarget(),
            0,
            &hotKeyRef
        )

        if regStatus == noErr {
            activeCombo = combo
            return true
        } else {
            unregister()
            return false
        }
    }

    public func unregister() {
        if let hotKeyRef {
            UnregisterEventHotKey(hotKeyRef)
            self.hotKeyRef = nil
        }
        if let eventHandlerRef {
            RemoveEventHandler(eventHandlerRef)
            self.eventHandlerRef = nil
        }
        activeCombo = nil
        handler = nil
    }
}
