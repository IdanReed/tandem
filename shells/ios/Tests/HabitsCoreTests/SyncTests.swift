import Foundation
import HabitsCore
import HabitsTestSupport
import XCTest

/// Sign-in and sync of the real core against the real dev-oidc and
/// habits-server, which `nix run .#swift-linux-test` starts on loopback
/// (`HABITS_TEST_ISSUER`, `HABITS_TEST_SERVER`). dev-oidc issues 5-second
/// access tokens and rotates the refresh token on every refresh, and the
/// core refreshes when a token expires within 60 s: every round refreshes.
final class SyncTests: XCTestCase {
    private var issuer = ""
    private var server = ""
    private var dirs: [TempDir] = []

    override func setUpWithError() throws {
        let env = ProcessInfo.processInfo.environment
        guard let issuer = env["HABITS_TEST_ISSUER"], let server = env["HABITS_TEST_SERVER"] else {
            throw XCTSkip("dev-oidc and habits-server aren't running (nix run .#swift-linux-test starts them)")
        }
        self.issuer = issuer
        self.server = server
    }

    override func tearDown() {
        dirs.forEach { $0.remove() }
    }

    private func device(user: String, secureStore: InMemorySecureStore, dir: TempDir? = nil) -> (TestShell, TempDir) {
        let dir = dir ?? TempDir()
        if !dirs.contains(where: { $0.path == dir.path }) { dirs.append(dir) }
        let environment = AppEnvironment(
            databasePath: dir.path + "/habits.db", filesDir: dir.path + "/files", cacheDir: dir.path + "/cache",
            appVersion: "0.1.0", debugBuild: true)
        let shell = TestShell(
            transport: URLSessionTransport(),
            browser: DirectAuthorizeAuthenticator(),
            authConfig: AuthConfig(allowInsecureIssuer: true, loginHint: user),
            // A debug build's: dev-oidc and habits-server are plain HTTP.
            allowInsecureHttp: true,
            secureStore: secureStore
        ) { processEffects in
            FfiBridge(databasePath: environment.databasePath, processEffects: processEffects)
        }
        shell.executor.sync { shell.core.start(environment: environment, systemDark: false) }
        XCTAssertTrue(shell.wait { !$0.loading })
        if shell.view.stack.last == .intro { shell.send(.intro(.done)) }
        return (shell, dir)
    }

    private func synced(_ v: ViewModel) -> Bool {
        v.sync.signedIn && v.sync.state == .idle && v.sync.pending == 0 && v.sync.label.hasPrefix("Last synced")
    }

    private func signIn(_ shell: TestShell) {
        shell.send(.settings(.tapped(key: .serverUrl)))
        XCTAssertTrue(shell.wait { if case .textInput? = $0.dialog { return true } else { return false } })
        shell.send(.dialog(.textConfirmed(text: server)))
        XCTAssertTrue(shell.wait { $0.dialog == nil })
        // dev-oidc as the sign-in server (a debug build's setting).
        shell.send(.settings(.tapped(key: .authServer)))
        XCTAssertTrue(shell.wait { if case .authServer? = $0.dialog { return true } else { return false } })
        shell.send(.dialog(.authServerSaved(issuer: issuer, clientId: "")))
        XCTAssertTrue(shell.wait { $0.dialog == nil })
        shell.send(.settings(.tapped(key: .signIn)))
    }

    func testSignInSyncAcrossDevicesWithRotatingRefreshTokens() throws {
        let user = "ios-\(UUID().uuidString.prefix(8).lowercased())"
        let storeA = InMemorySecureStore()
        var (a, dirA) = device(user: user, secureStore: storeA)

        // A habit made before signing in is pushed by the first round.
        a.send(.list(.createHabit))
        XCTAssertTrue(a.wait { $0.dialog != nil })
        a.send(.dialog(.habitTypePicked(numerical: false)))
        XCTAssertTrue(a.wait { $0.edit != nil })
        a.send(.edit(.save(name: "Synced", question: "", notes: "", category: "", unit: "", target: "")))
        XCTAssertTrue(a.wait { $0.row(named: "Synced") != nil })
        XCTAssertGreaterThan(a.view.sync.pending, 0)

        signIn(a)
        XCTAssertTrue(a.wait(timeout: 30) { self.synced($0) }, "A syncs: \(a.view.sync)")
        XCTAssertEqual(a.view.sync.account, user)
        let afterLogin = try XCTUnwrap(a.auth.storedSession())
        XCTAssertEqual(afterLogin.username, user)
        XCTAssertEqual(afterLogin.email, "\(user)@example.com")
        // Every round refreshed first (5 s tokens), and each refresh rotated
        // the refresh token: the stored one is the newest.
        XCTAssertGreaterThanOrEqual(storeA.writes.count, 2, "sign-in, then the refresh's Auth.Store")
        a.close()

        // B: a fresh install signed in as the same user gets the habit.
        let (b, _) = device(user: user, secureStore: InMemorySecureStore())
        defer { b.close() }
        signIn(b)
        XCTAssertTrue(b.wait(timeout: 30) { self.synced($0) && $0.row(named: "Synced") != nil }, "B: \(b.view.sync)")

        // B checks the habit; A, relaunched with the refresh token it
        // persisted, still signed in, refreshes with it (a stale, rotated-out
        // token would be refused as a reuse and sign A out) and pulls B's check.
        let uuid = try XCTUnwrap(b.view.row(named: "Synced")).uuid
        let today = b.view.list.days[0].date
        b.send(.list(.cellLongPressed(uuid: uuid, date: today, x: 0, y: 0)))
        b.send(.settings(.tapped(key: .syncNow)))
        XCTAssertTrue(b.wait(timeout: 30) { v in
            self.synced(v) && v.row(named: "Synced")?.cells[0].content == .glyph(glyph: .check, stroked: false)
        })

        (a, dirA) = device(user: user, secureStore: storeA, dir: dirA)
        defer { a.close() }
        XCTAssertTrue(a.wait(timeout: 30) { v in
            self.synced(v) && v.row(named: "Synced")?.cells[0].content == .glyph(glyph: .check, stroked: false)
        }, "A after relaunch: \(a.view.sync)")
        XCTAssertNotEqual(a.auth.storedSession()?.refreshToken, afterLogin.refreshToken, "rotated and persisted")

        // Signing out wipes the replica and forgets the tokens.
        a.send(.settings(.tapped(key: .signOut)))
        XCTAssertTrue(a.wait { if case .confirm? = $0.dialog { return true } else { return false } })
        a.send(.dialog(.confirmed))
        XCTAssertTrue(a.wait { !$0.sync.signedIn && $0.habitRows.isEmpty })
        XCTAssertNil(a.auth.storedSession())
    }
}
