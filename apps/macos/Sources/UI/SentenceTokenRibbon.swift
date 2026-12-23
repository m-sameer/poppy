import PoppyBridge
import SwiftUI

/// Interactive RTL/LTR word ribbon for sentence-level analysis with the S1
/// dependency arc band (`SPEC.md §8.4`).
///
/// Every token is wrapped in Unicode `FSI` (`U+2068`) … `PDI` (`U+2069`). When
/// `arcs` is non-empty, a 48 pt band is reserved above the chips: every
/// dependency is drawn as a faint quadratic Bézier from the dependent chip to
/// its head; the selected token's arc is highlighted in the accent color with
/// its UD relation label at the curve midpoint, and root tokens get a tick
/// (labeled when selected). Clicking a chip swaps in its parses.
///
/// Chip frames are measured in the ribbon's coordinate space (physical
/// coordinates), so the geometry is direction-agnostic: RTL ribbons wrap and
/// draw without special-casing.
public struct SentenceTokenRibbon: View {
    public let tokens: [TokenAnalysis]
    public let arcs: [DependencyArc]
    public let selectedIndex: Int
    public let language: Language
    public let sentenceText: String
    public let onSelectToken: (Int) -> Void

    /// Reserved vertical space for the dependency arc band (`SPEC.md §8.4`).
    private static let arcBandHeight: CGFloat = 48

    private static let ribbonSpace = "poppy.ribbon"

    /// Measured chip frames in the ribbon coordinate space, keyed by token
    /// index. Written by `onGeometryChange`, guarded against < 0.5 px churn.
    @State private var chipFrames: [Int: CGRect] = [:]

    public init(
        tokens: [TokenAnalysis],
        arcs: [DependencyArc],
        selectedIndex: Int,
        language: Language,
        sentenceText: String,
        onSelectToken: @escaping (Int) -> Void
    ) {
        self.tokens = tokens
        self.arcs = arcs
        self.selectedIndex = selectedIndex
        self.language = language
        self.sentenceText = sentenceText
        self.onSelectToken = onSelectToken
    }

    public var body: some View {
        let direction = BiDiFormatting.layoutDirection(for: language, surface: sentenceText)
        let showArcs = !arcs.isEmpty
        let selectedArc = arcs.first { $0.dependentIndex == selectedIndex }

        VStack(alignment: .leading, spacing: 4) {
            // ZStack so the arc band overlays the chip row's reserved top inset
            // exactly once: the band occupies the top 48 pt, and the chips start
            // at y == arcBandHeight (their measured tops anchor the arc endpoints).
            ZStack(alignment: .top) {
                if showArcs {
                    DependencyArcBand(
                        arcs: arcs,
                        selectedIndex: selectedIndex,
                        chipFrames: chipFrames
                    )
                    .frame(height: Self.arcBandHeight)
                }
                // Wrapping token flow (no horizontal scrolling — unreliable
                // inside the vertical body scroller on macOS).
                FlowLayout(spacing: 6, isRightToLeft: direction == .rightToLeft) {
                    ForEach(Array(tokens.enumerated()), id: \.offset) { idx, tok in
                        let isSelected = idx == selectedIndex
                        let isHeadOfSelected =
                            selectedArc != nil
                                && !selectedArc!.isRoot
                                && selectedArc!.headIndex == idx
                        Button(action: { onSelectToken(idx) }) {
                            Text(BiDiFormatting.isolate(tok.surface))
                                .font(
                                    BiDiFormatting.surfaceFont(
                                        for: language,
                                        size: 13,
                                        weight: isSelected ? .bold : .medium,
                                        surface: tok.surface
                                    )
                                )
                                .padding(.horizontal, 9)
                                .padding(.vertical, 4)
                                .background(
                                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                                        .fill(isSelected ? Color.accentColor : Color.primary.opacity(0.07))
                                )
                                .foregroundColor(isSelected ? .white : .primary)
                                .overlay(
                                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                                        .strokeBorder(Color.accentColor, lineWidth: 1.5)
                                        .opacity(isHeadOfSelected ? 1 : 0)
                                )
                        }
                        .buttonStyle(.plain)
                        .onGeometryChange(for: CGRect.self) { proxy in
                            proxy.frame(in: .named(Self.ribbonSpace))
                        } action: { frame in
                            // Guarded write: ignore < 0.5 px churn to avoid
                            // re-render loops while the panel resizes.
                            if let prev = chipFrames[idx] {
                                if abs(prev.midX - frame.midX) >= 0.5
                                    || abs(prev.midY - frame.midY) >= 0.5
                                {
                                    chipFrames[idx] = frame
                                }
                            } else {
                                chipFrames[idx] = frame
                            }
                        }
                    }
                }
                .padding(.top, showArcs ? Self.arcBandHeight : 0)
            }
            .coordinateSpace(name: Self.ribbonSpace)
            .padding(.vertical, 2)

            if showArcs {
                Text(DependencyArcs.caution)
                    .font(.caption2)
                    .foregroundColor(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// The dependency arc band: a static `Canvas` above the chip row that draws
/// every dependency edge from the measured chip frames. Arc endpoints sit at
/// the chip tops (clamped to the band bottom for chips in wrapped rows); the
/// control point lifts above the higher endpoint, plus a fixed increment per
/// row of vertical separation (`SPEC.md §8.4`).
private struct DependencyArcBand: View {
    let arcs: [DependencyArc]
    let selectedIndex: Int
    let chipFrames: [Int: CGRect]

    var body: some View {
        Canvas { context, size in
            let bandBottom = size.height
            guard !chipFrames.isEmpty else { return }
            let baseColor = Color.primary.opacity(0.4)
            let selectedColor = Color.accentColor

            for arc in arcs {
                guard let dFrame = chipFrames[arc.dependentIndex] else { continue }
                let isSelected = arc.dependentIndex == selectedIndex

                if arc.isRoot {
                    let x = dFrame.midX
                    let top = bandBottom - 10
                    var tick = Path()
                    tick.move(to: CGPoint(x: x, y: bandBottom))
                    tick.addLine(to: CGPoint(x: x, y: top))
                    context.stroke(
                        tick,
                        with: .color(isSelected ? selectedColor : baseColor),
                        lineWidth: isSelected ? 2 : 1.2
                    )
                    if isSelected {
                        Self.drawArcLabel(
                            &context,
                            text: "root",
                            at: CGPoint(x: x, y: top - 8),
                            pillColor: selectedColor
                        )
                    }
                    continue
                }

                guard let hFrame = chipFrames[arc.headIndex] else { continue }
                let xd = dFrame.midX
                let xh = hFrame.midX
                // Endpoint y: the chip's top, clamped to the band bottom so
                // arcs reaching wrapped (lower) rows still exit from the band.
                let yd = min(dFrame.minY, bandBottom)
                let yh = min(hFrame.minY, bandBottom)
                // Control point above the higher endpoint, plus a fixed lift
                // for each row of vertical separation below the first row.
                let higherTop = min(dFrame.minY, hFrame.minY)
                let rowLift = max(0, higherTop - bandBottom)
                let controlHeight = min(bandBottom * 0.92, 16 + 0.55 * abs(xh - xd))
                let p0 = CGPoint(x: xd, y: yd)
                let p2 = CGPoint(x: xh, y: yh)
                let control = CGPoint(
                    x: (xd + xh) / 2,
                    y: higherTop - controlHeight - rowLift
                )
                var path = Path()
                path.move(to: p0)
                path.addQuadCurve(to: p2, control: control)
                context.stroke(
                    path,
                    with: .color(isSelected ? selectedColor : baseColor),
                    lineWidth: isSelected ? 2 : 1.2
                )
                if isSelected {
                    // Quadratic Bézier point at t = 0.5: 0.25·P0 + 0.5·C + 0.25·P2.
                    let mid = CGPoint(
                        x: 0.25 * p0.x + 0.5 * control.x + 0.25 * p2.x,
                        y: 0.25 * p0.y + 0.5 * control.y + 0.25 * p2.y
                    )
                    Self.drawArcLabel(
                        &context,
                        text: arc.label,
                        at: mid,
                        pillColor: selectedColor
                    )
                }
            }
        }
    }

    /// Draws a relation label centered at `point` on a filled pill for
    /// legibility over the arc strokes.
    private static func drawArcLabel(
        _ context: inout GraphicsContext,
        text: String,
        at point: CGPoint,
        pillColor: Color
    ) {
        let resolved = context.resolve(
            Text(text)
                .font(.system(size: 10, weight: .medium, design: .monospaced))
                .foregroundColor(.white)
        )
        let textSize = resolved.measure(in: CGSize(width: 200, height: 40))
        let padH: CGFloat = 4
        let padV: CGFloat = 2
        let w = textSize.width + 2 * padH
        let h = textSize.height + 2 * padV
        let rect = CGRect(x: point.x - w / 2, y: point.y - h / 2, width: w, height: h)
        context.fill(
            Path(roundedRect: rect, cornerRadius: h / 2),
            with: .color(pillColor)
        )
        context.draw(resolved, at: point, anchor: .center)
    }
}
