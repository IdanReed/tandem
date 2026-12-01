import Foundation

#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Secret storage for one blob: the Keychain in the app
/// (`HabitsApp/Platform/KeychainStore.swift`), memory in tests.
public protocol SecureStore: AnyObject {
    func read() throws -> Data?
    func write(_ data: Data) throws
    func delete() throws
}

public final class InMemorySecureStore: SecureStore {
    private let lock = NSLock()
    private var data: Data?
    /// Every write, in order (tests check what was persisted when).
    public private(set) var writes: [Data] = []

    public init(_ data: Data? = nil) {
        self.data = data
    }

    public func read() throws -> Data? {
        lock.lock()
        defer { lock.unlock() }
        return data
    }

    public func write(_ data: Data) throws {
        lock.lock()
        defer { lock.unlock() }
        self.data = data
        writes.append(data)
    }

    public func delete() throws {
        lock.lock()
        defer { lock.unlock() }
        data = nil
    }
}

public enum WebAuthenticationError: Error, Equatable {
    case cancelled
    case failed(String)
}

/// The browser leg of the login: open `url`, return the redirect to
/// `callbackScheme`. `ASWebAuthenticationSession` in the app; tests run the
/// authorize request directly, as testkit's `NativeClient` does.
public protocol WebAuthenticator {
    func authenticate(
        url: URL, callbackScheme: String, ephemeral: Bool,
        completion: @escaping (Result<URL, WebAuthenticationError>) -> Void)
}

public struct AuthConfig {
    /// Replaces the core's issuer (the core has no setting for it yet; see
    /// docs/ios.md "Core gaps"). Debug builds read `HABITS_OIDC_ISSUER` from
    /// the environment or the Info.plist.
    public var issuerOverride: String?
    /// Accept an `http://` issuer (dev-oidc). Debug builds only.
    public var allowInsecureIssuer: Bool
    /// Sent as `login_hint` (dev-oidc picks that user without a page).
    public var loginHint: String?
    /// `prefersEphemeralWebBrowserSession`.
    public var ephemeralBrowserSession: Bool

    public init(
        issuerOverride: String? = nil, allowInsecureIssuer: Bool = false, loginHint: String? = nil,
        ephemeralBrowserSession: Bool = false
    ) {
        self.issuerOverride = issuerOverride
        self.allowInsecureIssuer = allowInsecureIssuer
        self.loginHint = loginHint
        self.ephemeralBrowserSession = ephemeralBrowserSession
    }
}

/// What the Keychain holds: the core's session plus what sign-out needs.
struct StoredAuth: Codable, Equatable {
    var accessToken: String
    var refreshToken: String
    var expiresAtMs: Int64
    var tokenEndpoint: String
    var username: String
    var email: String
    var clientId: String?
    var revocationEndpoint: String?

    init(_ session: AuthSession, clientId: String?, revocationEndpoint: String?) {
        accessToken = session.accessToken
        refreshToken = session.refreshToken
        expiresAtMs = session.expiresAtMs
        tokenEndpoint = session.tokenEndpoint
        username = session.username
        email = session.email
        self.clientId = clientId
        self.revocationEndpoint = revocationEndpoint
    }

    var session: AuthSession {
        AuthSession(
            accessToken: accessToken, refreshToken: refreshToken, expiresAtMs: expiresAtMs,
            tokenEndpoint: tokenEndpoint, username: username, email: email)
    }
}

/// `Auth` (docs/core.md, docs/dev-oidc.md): the browser login with
/// Authorization Code + PKCE, and the session in secure storage.
///
/// - `Load` reads the stored session.
/// - `SignIn` discovers the issuer, runs the browser leg, exchanges the code,
///   checks the ID token's nonce, **stores the session, then** answers. Only
///   one login runs at a time: a second `SignIn` while one is in flight gets
///   the same answer instead of a second browser session.
/// - `Store` is the core's token refresh (the core refreshes over `Http`,
///   one round at a time): the rotated session is written **synchronously**,
///   before the core's next request in the same batch is even looked at, so
///   a crash after the refresh can't lose the new refresh token.
/// - `SignOut` deletes the session, then revokes the refresh token, best
///   effort.
public final class AuthHandler {
    private let store: SecureStore
    private let browser: WebAuthenticator
    private let transport: HttpTransport
    private let clock: Clock
    private let config: AuthConfig
    private let random: (Int) -> [UInt8]

    private let lock = NSLock()
    private var signInWaiters: [(AuthResult) -> Void]?

    public init(
        store: SecureStore, browser: WebAuthenticator, transport: HttpTransport,
        clock: Clock = SystemClock(), config: AuthConfig = AuthConfig(),
        random: @escaping (Int) -> [UInt8] = PKCE.systemRandom
    ) {
        self.store = store
        self.browser = browser
        self.transport = transport
        self.clock = clock
        self.config = config
        self.random = random
    }

    public func handle(_ operation: AuthOperation, completion: @escaping (AuthResult) -> Void) {
        switch operation {
        case .load:
            completion(.session(session: storedSession()))
        case .store(let session):
            completion(persist(session))
        case .signOut:
            completion(signOut())
        case .signIn(let issuer, let clientId, let redirectUri, let scopes):
            signIn(issuer: issuer, clientId: clientId, redirectUri: redirectUri, scopes: scopes, completion: completion)
        }
    }

    /// The stored session, if any (also what tests inspect).
    public func storedSession() -> AuthSession? {
        storedAuth()?.session
    }

    // MARK: storage

    private func storedAuth() -> StoredAuth? {
        guard let data = try? store.read() else { return nil }
        return try? JSONDecoder().decode(StoredAuth.self, from: data)
    }

    private func persist(_ session: AuthSession) -> AuthResult {
        let previous = storedAuth()
        let stored = StoredAuth(
            session, clientId: previous?.clientId, revocationEndpoint: previous?.revocationEndpoint)
        do {
            try store.write(JSONEncoder().encode(stored))
            return .done
        } catch {
            return .failed(message: "Couldn't save the session: \(error)")
        }
    }

    private func signOut() -> AuthResult {
        let previous = storedAuth()
        do {
            try store.delete()
        } catch {
            return .failed(message: "Couldn't forget the session: \(error)")
        }
        if let previous, let endpoint = previous.revocationEndpoint, !previous.refreshToken.isEmpty,
            let url = URL(string: endpoint)
        {
            var pairs = [("token", previous.refreshToken), ("token_type_hint", "refresh_token")]
            if let clientId = previous.clientId { pairs.append(("client_id", clientId)) }
            transport.send(formRequest(url, pairs)) { _ in }
        }
        return .done
    }

    // MARK: sign-in

    private func signIn(
        issuer coreIssuer: String, clientId: String, redirectUri: String, scopes: [String],
        completion: @escaping (AuthResult) -> Void
    ) {
        lock.lock()
        if signInWaiters != nil {
            signInWaiters!.append(completion)
            lock.unlock()
            return
        }
        signInWaiters = [completion]
        lock.unlock()

        let finish: (AuthResult) -> Void = { [weak self] result in
            guard let self else { return }
            self.lock.lock()
            let waiters = self.signInWaiters ?? []
            self.signInWaiters = nil
            self.lock.unlock()
            waiters.forEach { $0(result) }
        }

        let issuer = config.issuerOverride ?? coreIssuer
        guard let discoveryURL = OIDCDiscovery.url(issuer: issuer), allowed(discoveryURL) else {
            return finish(.failed(message: "The sign-in server must use https: \(issuer)"))
        }
        getJSON(OIDCDiscovery.self, URLRequest(url: discoveryURL)) { [self] discovery in
            switch discovery {
            case .failure(let message):
                finish(.failed(message: "Sign-in server unreachable: \(message)"))
            case .success(let discovery):
                authorize(
                    discovery, clientId: clientId, redirectUri: redirectUri, scopes: scopes, finish: finish)
            }
        }
    }

    private func authorize(
        _ discovery: OIDCDiscovery, clientId: String, redirectUri: String, scopes: [String],
        finish: @escaping (AuthResult) -> Void
    ) {
        let pkce = PKCE.generate(random: random)
        var pairs = [
            ("response_type", "code"),
            ("client_id", clientId),
            ("redirect_uri", redirectUri),
            ("scope", scopes.joined(separator: " ")),
            ("state", pkce.state),
            ("nonce", pkce.nonce),
            ("code_challenge", pkce.challenge),
            ("code_challenge_method", "S256"),
        ]
        if let hint = config.loginHint { pairs.append(("login_hint", hint)) }
        guard let url = FormEncoding.url(discovery.authorizationEndpoint, adding: pairs), allowed(url),
            let tokenURL = URL(string: discovery.tokenEndpoint), allowed(tokenURL),
            let scheme = URL(string: redirectUri)?.scheme
        else {
            return finish(.failed(message: "The sign-in server's endpoints are invalid or not https"))
        }
        browser.authenticate(url: url, callbackScheme: scheme, ephemeral: config.ephemeralBrowserSession) {
            [self] outcome in
            switch outcome {
            case .failure(.cancelled):
                finish(.cancelled)
            case .failure(.failed(let message)):
                finish(.failed(message: message))
            case .success(let callback):
                let query = FormEncoding.query(of: callback)
                if let error = query["error"] {
                    // The user backed out on the issuer's page.
                    if error == "access_denied" { return finish(.cancelled) }
                    return finish(.failed(message: query["error_description"] ?? error))
                }
                guard query["state"] == pkce.state, let code = query["code"] else {
                    return finish(.failed(message: "The sign-in response didn't match the request"))
                }
                exchange(
                    code: code, pkce: pkce, tokenURL: tokenURL, discovery: discovery, clientId: clientId,
                    redirectUri: redirectUri, finish: finish)
            }
        }
    }

    private func exchange(
        code: String, pkce: PKCE, tokenURL: URL, discovery: OIDCDiscovery, clientId: String,
        redirectUri: String, finish: @escaping (AuthResult) -> Void
    ) {
        let request = formRequest(
            tokenURL,
            [
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirectUri),
                ("code_verifier", pkce.verifier),
                ("client_id", clientId),
            ])
        getJSON(OIDCTokenResponse.self, request, acceptErrors: true) { [self] response in
            switch response {
            case .failure(let message):
                return finish(.failed(message: "Token request failed: \(message)"))
            case .success(let token):
                guard let accessToken = token.accessToken else {
                    return finish(.failed(message: token.errorDescription ?? token.error ?? "No access token"))
                }
                var claims = IDTokenClaims()
                if let idToken = token.idToken {
                    guard let decoded = IDTokenClaims.decode(jwt: idToken) else {
                        return finish(.failed(message: "Unreadable ID token"))
                    }
                    guard decoded.nonce == pkce.nonce else {
                        return finish(.failed(message: "The ID token's nonce doesn't match"))
                    }
                    claims = decoded
                }
                let nowMs = Int64((clock.now().timeIntervalSince1970 * 1000).rounded(.down))
                let session = AuthSession(
                    accessToken: accessToken,
                    refreshToken: token.refreshToken ?? "",
                    expiresAtMs: nowMs + (token.expiresIn ?? 300) * 1000,
                    tokenEndpoint: discovery.tokenEndpoint,
                    username: claims.preferredUsername ?? claims.sub ?? "",
                    email: claims.email ?? "")
                let stored = StoredAuth(
                    session, clientId: clientId, revocationEndpoint: discovery.revocationEndpoint)
                do {
                    try store.write(JSONEncoder().encode(stored))
                } catch {
                    return finish(.failed(message: "Couldn't save the session: \(error)"))
                }
                finish(.session(session: session))
            }
        }
    }

    // MARK: HTTP

    private func allowed(_ url: URL) -> Bool {
        switch url.scheme?.lowercased() {
        case "https": return true
        case "http": return config.allowInsecureIssuer
        default: return false
        }
    }

    private func formRequest(_ url: URL, _ pairs: [(String, String)]) -> URLRequest {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 30)
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.httpBody = Data(FormEncoding.encode(pairs).utf8)
        return request
    }

    /// Decodes a JSON body. Non-2xx statuses fail, unless `acceptErrors`
    /// (token errors are JSON bodies with 400).
    private func getJSON<T: Decodable>(
        _ type: T.Type, _ request: URLRequest, acceptErrors: Bool = false,
        completion: @escaping (Result<T, AuthFlowError>) -> Void
    ) {
        transport.send(request) { outcome in
            switch outcome {
            case .failure(let error):
                completion(.failure(AuthFlowError(String(describing: error))))
            case .success(let (response, body)):
                guard (200..<300).contains(response.statusCode) || acceptErrors else {
                    return completion(.failure(AuthFlowError("HTTP \(response.statusCode)")))
                }
                do {
                    completion(.success(try JSONDecoder().decode(T.self, from: body)))
                } catch {
                    completion(.failure(AuthFlowError("HTTP \(response.statusCode), unreadable body")))
                }
            }
        }
    }
}

struct AuthFlowError: Error, CustomStringConvertible {
    let description: String

    init(_ description: String) {
        self.description = description
    }
}
