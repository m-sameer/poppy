import SwiftUI

/// Minimal wrapping layout (rows wrap when they exceed the proposed
/// width, optionally right-to-left). Horizontal scrollers nested inside a
/// vertical scroller do not reliably scroll on macOS, so nothing here scrolls
/// sideways. Use it inside a left-to-right environment: it mirrors by itself.
struct FlowLayout: Layout {
    var spacing: CGFloat = 6
    var isRightToLeft: Bool = false

    private func wrappedRows(maxWidth: CGFloat, subviews: Subviews) -> [[CGSize]] {
        var rows: [[CGSize]] = []
        var current: [CGSize] = []
        var currentWidth: CGFloat = 0
        for subview in subviews {
            var size = subview.sizeThatFits(.unspecified)
            if size.width > maxWidth {
                size = subview.sizeThatFits(ProposedViewSize(width: maxWidth, height: nil))
            }
            let needed = current.isEmpty ? size.width : currentWidth + spacing + size.width
            if !current.isEmpty && needed > maxWidth {
                rows.append(current)
                current = [size]
                currentWidth = size.width
            } else {
                current.append(size)
                currentWidth = needed
            }
        }
        if !current.isEmpty {
            rows.append(current)
        }
        return rows
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Void) -> CGSize {
        let rows = wrappedRows(maxWidth: proposal.width ?? .infinity, subviews: subviews)
        let rowHeights: [CGFloat] = rows.map { row in
            let tallest: CGFloat = row.map(\.height).max() ?? 0
            return tallest
        }
        let vSpacing: CGFloat = rows.isEmpty ? 0 : spacing * CGFloat(rows.count - 1)
        let height = rowHeights.reduce(0, +) + vSpacing
        let rowWidths: [CGFloat] = rows.map { row in
            let sum: CGFloat = row.map(\.width).reduce(0, +)
            let hSpacing: CGFloat = spacing * CGFloat(max(0, row.count - 1))
            return sum + hSpacing
        }
        let widestRow: CGFloat = rowWidths.max() ?? 0
        return CGSize(width: proposal.width ?? widestRow, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Void) {
        let rows = wrappedRows(maxWidth: bounds.width, subviews: subviews)
        var y = bounds.minY
        var index = 0
        for row in rows {
            let rowHeight = row.map(\.height).max() ?? 0
            var x = isRightToLeft ? bounds.maxX : bounds.minX
            for size in row {
                let centeredY = y + (rowHeight - size.height) / 2
                if isRightToLeft {
                    x -= size.width
                    subviews[index].place(at: CGPoint(x: x, y: centeredY), proposal: ProposedViewSize(size))
                    x -= spacing
                } else {
                    subviews[index].place(at: CGPoint(x: x, y: centeredY), proposal: ProposedViewSize(size))
                    x += size.width + spacing
                }
                index += 1
            }
            y += rowHeight + spacing
        }
    }
}
