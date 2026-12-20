import PoppyBridge
import SwiftUI

/// Offline etymology card displaying origin badge, BiDi-safe ancestry steps, and cleaned summary.
public struct EtymologyCard: View {
    public let etymology: EtymologyEntry

    public init(etymology: EtymologyEntry) {
        self.etymology = etymology
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text("ETYMOLOGY")
                    .font(.system(size: 10, weight: .bold, design: .rounded))
                    .foregroundColor(.orange)

                if let origin = etymology.originLang, !origin.isEmpty {
                    Text(BiDiFormatting.isolate(origin))
                        .font(.system(size: 10, weight: .semibold))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1.5)
                        .background(Capsule().fill(Color.orange.opacity(0.16)))
                        .foregroundColor(.orange)
                }

                Spacer()
            }

            if !etymology.steps.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 4) {
                        ForEach(Array(etymology.steps.enumerated()), id: \.offset) { idx, step in
                            if idx > 0 {
                                Text("→")
                                    .font(.caption2)
                                    .foregroundColor(.secondary)
                            }
                            let label = step.term.map { "\(step.lang) \(BiDiFormatting.isolate($0))" } ?? step.lang
                            Text(label)
                                .font(.system(size: 11))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(
                                    RoundedRectangle(cornerRadius: 5, style: .continuous)
                                        .fill(Color.primary.opacity(0.06))
                                )
                        }
                    }
                }
            }

            Text(BiDiFormatting.isolate(etymology.summary))
                .font(.caption)
                .foregroundColor(.primary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Color.orange.opacity(0.08))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .stroke(Color.orange.opacity(0.32), lineWidth: 0.7)
        )
    }
}
