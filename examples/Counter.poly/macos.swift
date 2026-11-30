import SwiftUI
import PolyCore

struct CounterView: View {
    @State private var count = poly_initial(0)
    var body: some View {
        VStack(spacing: 12) {
            Text(String(count)).font(.largeTitle)
            Button("Increment") { count = poly_increment(count) }
        }.padding(32)
    }
}

@main
struct CounterApp: App {
    var body: some Scene { WindowGroup("Counter") { CounterView() } }
}
