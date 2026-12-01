#if canImport(SwiftUI)
import HabitsKit
import SwiftUI

extension Glyph {
    /// The SF Symbol standing in for upstream's FontAwesome glyph.
    public var symbolName: String {
        switch self {
        case .check: return "checkmark"
        case .times: return "xmark"
        case .skipped: return "minus"
        case .question: return "questionmark"
        case .arrowCircleUp: return "arrow.up.circle"
        case .arrowCircleDown: return "arrow.down.circle"
        }
    }
}

/// A checkmark glyph. `stroked` (YES_AUTO) is drawn outlined and smaller
/// upstream; here: the thinnest weight, slightly smaller.
public struct GlyphView: View {
    let glyph: Glyph
    let stroked: Bool
    let size: CGFloat
    let color: Color

    public init(_ glyph: Glyph, stroked: Bool = false, size: CGFloat = 18, color: Color) {
        self.glyph = glyph
        self.stroked = stroked
        self.size = size
        self.color = color
    }

    public var body: some View {
        Image(systemName: glyph.symbolName)
            .font(.system(size: stroked ? size * (glyph == .question ? 12 : 13) / 14 : size,
                          weight: stroked ? .ultraLight : .bold))
            .foregroundStyle(color)
    }
}

/// Upstream's ring (`RingView`): a track and an arc from twelve o'clock,
/// clockwise.
public struct Ring: View {
    let fraction: Double
    let color: Color
    let track: Color
    let lineWidth: CGFloat

    public init(fraction: Double, color: Color, track: Color, lineWidth: CGFloat = 4) {
        self.fraction = fraction
        self.color = color
        self.track = track
        self.lineWidth = lineWidth
    }

    public var body: some View {
        ZStack {
            Circle().stroke(track, lineWidth: lineWidth)
            Circle()
                .trim(from: 0, to: CGFloat(max(0, min(1, fraction))))
                .stroke(color, style: StrokeStyle(lineWidth: lineWidth, lineCap: .butt))
                .rotationEffect(.degrees(-90))
        }
        .padding(lineWidth / 2)
    }
}
#endif
