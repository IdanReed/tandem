import Foundation
import HabitsKit
import HabitsTestSupport
import XCTest

#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// The shell's Core with a fake bridge: what it resolves, what it doesn't,
/// in which order, on which thread.
final class CoreTests: XCTestCase {
    private let session = AuthSession(
        accessToken: "access-2", refreshToken: "refresh-2", expiresAtMs: 2_000_000_000_000,
        tokenEndpoint: "https://auth.example/token/", username: "alice", email: "alice@example.com")

    func testEventsGoToTheBridgeAsBincode() {
        let (shell, bridge) = fakeBridgeShell()
        defer { shell.close() }
        shell.send(.list(.createHabit))
        shell.send(.settings(.tapped(key: .signIn)))
        XCTAssertEqual(bridge.events, [.list(.createHabit), .settings(.tapped(key: .signIn))])
    }

    func testRenderRereadsTheViewAndFireAndForgetIsNeverResolved() {
        let (shell, bridge) = fakeBridgeShell()
        defer { shell.close() }
        var next = ViewModel.placeholder
        next.loading = false
        next.list.title = "Habits"
        bridge.viewModel = next
        bridge.emit([
            Request(id: 1, effect: .render(RenderOperation())),
            Request(id: 2, effect: .platform(.haptic)),
            Request(id: 3, effect: .notify(.cancel(habit: "h"))),
            Request(id: 4, effect: .widgets(.update(widgets: []))),
        ])
        XCTAssertTrue(shell.wait { $0.list.title == "Habits" })
        XCTAssertTrue(shell.executor.wait { shell.platform.calls == [.haptic] })
        XCTAssertTrue(shell.executor.wait { shell.reloader.reloads == 1 })
        // Nothing is resolved: these requests have no output (Crux would
        // reject a resolve of a fire-and-forget request).
        Thread.sleep(forTimeInterval: 0.05)
        XCTAssertTrue(bridge.resolved.isEmpty)
    }

    func testTimeIsResolvedWithTheOffsetAtThatInstant() throws {
        let clock = FixedClock(date: Date(timeIntervalSince1970: 1_422_172_800.5), offsetSeconds: -5 * 3600)
        let (shell, bridge) = fakeBridgeShell(clock: clock)
        defer { shell.close() }
        bridge.emit([Request(id: 9, effect: .time(.now)), Request(id: 10, effect: .time(.after(millis: 30)))])
        XCTAssertTrue(shell.executor.wait { bridge.resolved.count == 2 })
        let byId = Dictionary(uniqueKeysWithValues: bridge.resolved.map { ($0.id, $0.output) })
        XCTAssertEqual(
            try TimeResult.fromBincode(byId[9]!), .now(epochMs: 1_422_172_800_500, utcOffsetMs: -18_000_000))
        XCTAssertEqual(try TimeResult.fromBincode(byId[10]!), .elapsed)
        XCTAssertEqual(bridge.resolved.map(\.id), [9, 10], "the timer resolves after Now")
    }

    /// A token refresh (`Auth.Store`) and the request that uses the new token
    /// arrive in one batch (`store.and(next)` in the core's sync): the new
    /// session must be in secure storage before the request is even sent.
    func testRotatedSessionIsPersistedBeforeTheNextRequestInTheBatch() throws {
        var storedWhenSent: AuthSession??
        let store = InMemorySecureStore()
        let transport = FakeTransport { request in
            FakeTransport.response(request.url!, status: 200, json: "{}")
        }
        let (shell, bridge) = fakeBridgeShell(transport: transport, secureStore: store)
        defer { shell.close() }
        transport.onSend = { _ in storedWhenSent = .some(shell.auth.storedSession()) }
        let post = HttpRequest(
            method: "POST", url: "https://habits.example/api/v1/sync",
            headers: [HttpHeader(name: "Authorization", value: "Bearer access-2")], body: Array("{}".utf8))
        bridge.emit([Request(id: 1, effect: .auth(.store(session: session))), Request(id: 2, effect: .http(post))])
        XCTAssertTrue(shell.executor.wait { bridge.resolved.count == 2 })
        XCTAssertEqual(storedWhenSent, .some(session))
        XCTAssertEqual(store.writes.count, 1)
        let byId = Dictionary(uniqueKeysWithValues: bridge.resolved.map { ($0.id, $0.output) })
        XCTAssertEqual(try AuthResult.fromBincode(byId[1]!), .done)
        guard case .ok(let response) = try HttpResult.fromBincode(byId[2]!) else { return XCTFail("ok") }
        XCTAssertEqual(response.status, 200)
        XCTAssertEqual(transport.requests.first?.value(forHTTPHeaderField: "Authorization"), "Bearer access-2")
    }

    func testAuthLoadAnswersTheStoredSessionAndSignOutForgetsIt() throws {
        let (shell, bridge) = fakeBridgeShell()
        defer { shell.close() }
        bridge.emit([Request(id: 1, effect: .auth(.load))])
        XCTAssertTrue(shell.executor.wait { bridge.resolved.count == 1 })
        XCTAssertEqual(try AuthResult.fromBincode(bridge.resolved[0].output), .session(session: nil))

        bridge.emit([Request(id: 2, effect: .auth(.store(session: session)))])
        bridge.emit([Request(id: 3, effect: .auth(.load))])
        XCTAssertTrue(shell.executor.wait { bridge.resolved.count == 3 })
        XCTAssertEqual(try AuthResult.fromBincode(bridge.resolved[2].output), .session(session: session))

        bridge.emit([Request(id: 4, effect: .auth(.signOut)), Request(id: 5, effect: .auth(.load))])
        XCTAssertTrue(shell.executor.wait { bridge.resolved.count == 5 })
        XCTAssertEqual(try AuthResult.fromBincode(bridge.resolved[3].output), .done)
        XCTAssertEqual(try AuthResult.fromBincode(bridge.resolved[4].output), .session(session: nil))
    }

    func testClosedCoreIgnoresLateEffects() {
        let (shell, bridge) = fakeBridgeShell()
        shell.close()
        XCTAssertTrue(bridge.closed)
        bridge.emit([Request(id: 1, effect: .time(.now))])
        Thread.sleep(forTimeInterval: 0.05)
        XCTAssertTrue(bridge.resolved.isEmpty)
    }

    func testBackgroundSyncWaitsForTheRound() {
        var view = ViewModel.placeholder
        view.loading = false
        view.sync = SyncVm(
            state: .idle, label: "", pending: 1, pendingLabel: "1 changes waiting to sync", error: nil, signedIn: true,
            account: "alice")
        let (shell, bridge) = fakeBridgeShell(view: view)
        defer { shell.close() }
        var result: Bool?
        let sync = BackgroundSync(core: shell.executor.sync { shell.core })
        shell.executor.sync { sync.run(timeout: 5) { result = $0 } }
        XCTAssertEqual(bridge.events, [.app(.syncRequested)])
        // The core starts the round…
        bridge.viewModel.sync.state = .syncing
        bridge.emit([Request(id: 1, effect: .render(RenderOperation()))])
        XCTAssertTrue(shell.wait { $0.sync.state == .syncing })
        XCTAssertNil(shell.executor.sync { result })
        // … and ends it.
        bridge.viewModel.sync.state = .idle
        bridge.emit([Request(id: 2, effect: .render(RenderOperation()))])
        XCTAssertTrue(shell.executor.wait { result == true })
    }

    func testBackgroundSyncWhenSignedOutFinishes() {
        var view = ViewModel.placeholder
        view.loading = false
        view.sync.state = .signedOut
        let (shell, _) = fakeBridgeShell(view: view)
        defer { shell.close() }
        var result: Bool?
        let sync = BackgroundSync(core: shell.executor.sync { shell.core })
        shell.executor.sync { sync.run(timeout: 5) { result = $0 } }
        XCTAssertTrue(shell.executor.wait(timeout: 2) { result == true })
    }

    /// A cold launch: the request goes in at once (the core queues it), and
    /// the wait lasts until the core has read the stored session.
    func testBackgroundSyncWaitsWhileTheAccountLoads() {
        let (shell, bridge) = fakeBridgeShell(view: .placeholder)
        defer { shell.close() }
        var result: Bool?
        let sync = BackgroundSync(core: shell.executor.sync { shell.core })
        shell.executor.sync { sync.run(timeout: 5) { result = $0 } }
        XCTAssertEqual(bridge.events, [.app(.syncRequested)])
        Thread.sleep(forTimeInterval: 0.1)
        XCTAssertNil(shell.executor.sync { result }, "still loading")
        // Loaded, signed in: the queued request's round runs and ends.
        bridge.viewModel.loading = false
        bridge.viewModel.sync = SyncVm(
            state: .syncing, label: "", pending: 0, pendingLabel: nil, error: nil, signedIn: true, account: "alice")
        bridge.emit([Request(id: 1, effect: .render(RenderOperation()))])
        XCTAssertTrue(shell.wait { $0.sync.state == .syncing })
        XCTAssertNil(shell.executor.sync { result })
        bridge.viewModel.sync.state = .idle
        bridge.emit([Request(id: 2, effect: .render(RenderOperation()))])
        XCTAssertTrue(shell.executor.wait { result == true })
    }
}
