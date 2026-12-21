import AppKit
import Carbon
import QuartzCore
import SwiftUI

/// Non-activating floating `NSPanel` for displaying Poppy morphological analyses
/// without stealing focus from the user's active application (`SPEC.md §8.1`).
public final class FloatingPanel: NSPanel {
    public var isPinned: Bool = false
    private var pendingDismissToken: UUID?
    private var globalMouseMonitor: Any?
    private var globalKeyMonitor: Any?
    private var localKeyMonitor: Any?

    public init(contentView: NSView) {
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: 480, height: 220),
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
    /// and shows it without activating the Poppy app. First appearance fades/rises
    /// in over 0.18s (skipped under Reduce Motion); re-showing an already-visible
    /// panel (new lookup) just repositions it instantly.
    public func show(near anchorRect: CGRect) {
        pendingDismissToken = nil
        let wasVisible = isVisible

        // Force a layout pass first: fittingSize measured against stale
        // (e.g. loading-state) layout undersizes the panel for the
        // freshly presented content.
        contentView?.layoutSubtreeIfNeeded()
        let fittingSize = contentView?.fittingSize ?? NSSize(width: 480, height: 300)

        let targetScreen = Self.screenContaining(rect: anchorRect) ?? NSScreen.main ?? NSScreen.screens.first
        let visibleFrame = targetScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let panelSize = Self.clampedSize(for: fittingSize, in: visibleFrame)
        let origin = Self.clampedOrigin(
            anchorRect: anchorRect,
            panelSize: panelSize,
            visibleFrame: visibleFrame
        )

        if wasVisible {
            alphaValue = 1
            setFrame(NSRect(origin: origin, size: panelSize), display: true)
            orderFrontRegardless()
        } else if Self.prefersReducedMotion {
            alphaValue = 1
            setFrame(NSRect(origin: origin, size: panelSize), display: true)
            orderFrontRegardless()
        } else {
            // Fade in while rising 6pt into place.
            let startOrigin = CGPoint(x: origin.x, y: origin.y - 6)
            setFrame(NSRect(origin: startOrigin, size: panelSize), display: false)
            alphaValue = 0
            orderFrontRegardless()
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.18
                context.timingFunction = CAMediaTimingFunction(name: .easeOut)
                animator().alphaValue = 1
                animator().setFrameOrigin(origin)
            }
        }
        installDismissMonitors()

        // SwiftUI layout settles asynchronously after @Published changes;
        // refit on the next runloop turn so the measured height reflects
        // the presented content, not the previous state.
        DispatchQueue.main.async { [weak self] in
            self?.refitPreservingPosition()
        }
    }

    /// Clamps a fitting size to comfortable panel bounds that also fit
    /// the target screen's visible frame.
    static func clampedSize(for fitting: NSSize, in visibleFrame: CGRect) -> NSSize {
        let maxWidth = min(560, max(360, visibleFrame.width - 40))
        let maxHeight = min(640, max(320, visibleFrame.height - 40))
        return NSSize(
            width: max(360, min(maxWidth, fitting.width)),
            // 300pt floor: below this the chip row + lemma block are
            // squeezed into a scrolling strip (user-reported 2026-12-21).
            height: max(300, min(maxHeight, fitting.height))
        )
    }

    /// Recomputes the panel frame from the content's current fitting size
    /// (e.g. after the sentence ribbon attaches or the selected token
    /// changes), keeping the top edge anchored and the panel on-screen.
    /// Animated unless Reduce Motion is preferred.
    public func refitPreservingPosition() {
        guard isVisible else { return }
        contentView?.layoutSubtreeIfNeeded()
        let fittingSize = contentView?.fittingSize ?? frame.size
        let targetScreen = Self.screenContaining(rect: frame) ?? NSScreen.main ?? NSScreen.screens.first
        let visibleFrame = targetScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let newSize = Self.clampedSize(for: fittingSize, in: visibleFrame)
        if abs(newSize.width - frame.width) < 1 && abs(newSize.height - frame.height) < 1 {
            return
        }
        let margin: CGFloat = 10
        let originX = min(
            max(frame.midX - newSize.width / 2, visibleFrame.minX + margin),
            max(visibleFrame.minX + margin, visibleFrame.maxX - newSize.width - margin)
        )
        let originY = min(
            max(frame.maxY - newSize.height, visibleFrame.minY + margin),
            max(visibleFrame.minY + margin, visibleFrame.maxY - newSize.height - margin)
        )
        let newFrame = NSRect(x: originX, y: originY, width: newSize.width, height: newSize.height)
        if Self.prefersReducedMotion {
            setFrame(newFrame, display: true)
        } else {
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.15
                context.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                animator().setFrame(newFrame, display: true)
            }
        }
    }

    public func dismiss() {
        removeDismissMonitors()
        guard isVisible else {
            orderOut(nil)
            return
        }
        if Self.prefersReducedMotion {
            alphaValue = 1
            orderOut(nil)
            return
        }
        // Fade out (0.12s), then hide. A show() before completion cancels
        // the hide via the token check.
        let token = UUID()
        pendingDismissToken = token
        NSAnimationContext.runAnimationGroup(
            { context in
                context.duration = 0.12
                context.timingFunction = CAMediaTimingFunction(name: .easeIn)
                animator().alphaValue = 0
            },
            completionHandler: { [weak self] in
                guard let self, self.pendingDismissToken == token else { return }
                self.orderOut(nil)
                self.alphaValue = 1
                self.pendingDismissToken = nil
            }
        )
    }

    private static var prefersReducedMotion: Bool {
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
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
