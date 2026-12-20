import AppKit
import Carbon
import SwiftUI

/// Non-activating floating `NSPanel` for displaying Poppy morphological analyses
/// without stealing focus from the user's active application (`SPEC.md §8.1`).
public final class FloatingPanel: NSPanel {
    public var isPinned: Bool = false
    private var globalMouseMonitor: Any?
    private var globalKeyMonitor: Any?
    private var localKeyMonitor: Any?

    public init(contentView: NSView) {
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: 440, height: 220),
            styleMask: [.nonactivatingPanel, .titled, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )

        self.level = .floating
        self.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        self.isFloatingPanel = true
        self.becomesKeyOnlyIfNeeded = true
        self.hidesOnDeactivate = false
        self.isReleasedWhenClosed = false
        self.titleVisibility = .hidden
        self.titlebarAppearsTransparent = true
        self.isMovableByWindowBackground = true
        self.backgroundColor = .clear
        self.isOpaque = false
        self.hasShadow = true

        standardWindowButton(.closeButton)?.isHidden = true
        standardWindowButton(.miniaturizeButton)?.isHidden = true
        standardWindowButton(.zoomButton)?.isHidden = true

        self.contentView = contentView
    }

    deinit {
        removeDismissMonitors()
    }

    public override var canBecomeKey: Bool {
        true
    }

    public override var canBecomeMain: Bool {
        false
    }

    public override func cancelOperation(_ sender: Any?) {
        dismiss()
    }

    /// Positions the panel near `anchorRect`, clamped to the active screen's `visibleFrame`,
    /// and shows it without activating the Poppy app.
    public func show(near anchorRect: CGRect) {
        let fittingSize = contentView?.fittingSize ?? NSSize(width: 440, height: 220)
        let panelSize = NSSize(
            width: max(360, min(520, fittingSize.width)),
            height: max(140, min(520, fittingSize.height))
        )

        let targetScreen = Self.screenContaining(rect: anchorRect) ?? NSScreen.main ?? NSScreen.screens.first
        let visibleFrame = targetScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let origin = Self.clampedOrigin(
            anchorRect: anchorRect,
            panelSize: panelSize,
            visibleFrame: visibleFrame
        )

        setFrame(NSRect(origin: origin, size: panelSize), display: true)
        orderFrontRegardless()
        installDismissMonitors()
    }

    public func dismiss() {
        removeDismissMonitors()
        orderOut(nil)
    }

    // MARK: - Dismiss Event Monitors

    private func installDismissMonitors() {
        removeDismissMonitors()

        globalMouseMonitor = NSEvent.addGlobalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]
        ) { [weak self] _ in
            guard let self, self.isVisible, !self.isPinned else { return }
            let clickLocation = NSEvent.mouseLocation
            if !self.frame.contains(clickLocation) {
                DispatchQueue.main.async {
                    self.dismiss()
                }
            }
        }

        globalKeyMonitor = NSEvent.addGlobalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, self.isVisible else { return }
            if event.keyCode == UInt16(kVK_Escape) {
                DispatchQueue.main.async {
                    self.dismiss()
                }
            }
        }

        localKeyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, self.isVisible else { return event }
            if event.keyCode == UInt16(kVK_Escape) {
                self.dismiss()
                return nil
            }
            return event
        }
    }

    private func removeDismissMonitors() {
        if let globalMouseMonitor {
            NSEvent.removeMonitor(globalMouseMonitor)
            self.globalMouseMonitor = nil
        }
        if let globalKeyMonitor {
            NSEvent.removeMonitor(globalKeyMonitor)
            self.globalKeyMonitor = nil
        }
        if let localKeyMonitor {
            NSEvent.removeMonitor(localKeyMonitor)
            self.localKeyMonitor = nil
        }
    }

    // MARK: - Pure Testable Geometry Helpers

    private static func screenContaining(rect: CGRect) -> NSScreen? {
        let center = CGPoint(x: rect.midX, y: rect.midY)
        return NSScreen.screens.first { $0.frame.contains(center) }
    }

    /// Computes a screen-clamped panel origin near `anchorRect` (AppKit bottom-left coordinates).
    /// Prefers placing the panel directly below the selection; flips above if insufficient space below.
    public static func clampedOrigin(
        anchorRect: CGRect,
        panelSize: CGSize,
        visibleFrame: CGRect,
        margin: CGFloat = 10
    ) -> CGPoint {
        // Horizontal: align with anchor left, clamped within visibleFrame.
        let minX = visibleFrame.minX + margin
        let maxX = max(minX, visibleFrame.maxX - panelSize.width - margin)
        let x = min(max(anchorRect.minX, minX), maxX)

        // Vertical: prefer below anchorRect (smaller Y in AppKit); flip above if it overflows bottom.
        let belowY = anchorRect.minY - panelSize.height - margin
        let aboveY = anchorRect.maxY + margin

        let minY = visibleFrame.minY + margin
        let maxY = max(minY, visibleFrame.maxY - panelSize.height - margin)

        let preferredY: CGFloat
        if belowY >= minY {
            preferredY = belowY
        } else if aboveY <= maxY {
            preferredY = aboveY
        } else {
            preferredY = min(max(belowY, minY), maxY)
        }

        let clampedY = min(max(preferredY, minY), maxY)
        return CGPoint(x: x, y: clampedY)
    }
}
