import Foundation
import HabitsKit
import HabitsTestSupport
import XCTest

#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// crux_http's protocol: every completed exchange is `Ok` (4xx and 5xx
/// included, crux_http turns them into errors itself); only transport
/// failures are `Err`.
final class HttpHandlerTests: XCTestCase {
    private func perform(_ request: HttpRequest, _ transport: FakeTransport, debugBuild: Bool = false) -> HttpResult {
        var result: HttpResult?
        HttpHandler(transport: transport, allowInsecure: debugBuild).perform(request) { result = $0 }
        return result!
    }

    private let post = HttpRequest(
        method: "POST", url: "https://habits.example/api/v1/sync",
        headers: [
            HttpHeader(name: "Authorization", value: "Bearer t"),
            HttpHeader(name: "Content-Type", value: "application/json"),
            HttpHeader(name: "X-Repeat", value: "1"), HttpHeader(name: "X-Repeat", value: "2"),
        ],
        body: Array(#"{"cursor":0}"#.utf8))

    func testStatusesAreResponses() {
        for status in [200, 204, 400, 401, 404, 500, 503] {
            let transport = FakeTransport { request in
                FakeTransport.response(request.url!, status: status, json: #"{"error":"x"}"#, headers: ["X-Trace": "abc"])
            }
            guard case .ok(let response) = perform(post, transport) else {
                XCTFail("HTTP \(status) must be a response")
                continue
            }
            XCTAssertEqual(response.status, UInt16(status))
            XCTAssertEqual(response.body, Array(#"{"error":"x"}"#.utf8))
            XCTAssertTrue(response.headers.contains(HttpHeader(name: "X-Trace", value: "abc")), "\(response.headers)")
        }
    }

    func testRequestIsMappedFaithfully() {
        let transport = FakeTransport { request in FakeTransport.response(request.url!, status: 200, json: "{}") }
        _ = perform(post, transport)
        let sent = transport.requests[0]
        XCTAssertEqual(sent.httpMethod, "POST")
        XCTAssertEqual(sent.url?.absoluteString, "https://habits.example/api/v1/sync")
        XCTAssertEqual(sent.value(forHTTPHeaderField: "Authorization"), "Bearer t")
        XCTAssertEqual(sent.value(forHTTPHeaderField: "Content-Type"), "application/json")
        XCTAssertEqual(sent.value(forHTTPHeaderField: "X-Repeat"), "1,2", "repeated headers are kept")
        XCTAssertEqual(sent.httpBody, Data(#"{"cursor":0}"#.utf8))
        XCTAssertEqual(sent.cachePolicy, .reloadIgnoringLocalCacheData)

        let get = HttpRequest(method: "GET", url: "https://habits.example/healthz", headers: [], body: [])
        _ = perform(get, transport)
        XCTAssertNil(transport.requests[1].httpBody)
    }

    /// AuthHandler's gate: a release build never sends plain HTTP (the
    /// bearer token and the habits would go in the clear), even if the core
    /// asked; a debug build does, for dev-oidc and a local habits-server.
    func testPlainHTTPOnlyInADebugBuild() {
        let transport = FakeTransport { request in FakeTransport.response(request.url!, status: 200, json: "{}") }
        let plain = HttpRequest(
            method: "POST", url: "http://127.0.0.1:10310/api/v1/sync",
            headers: [HttpHeader(name: "Authorization", value: "Bearer t")], body: Array("{}".utf8))
        for url in ["http://127.0.0.1:10310/api/v1/sync", "HTTP://habits.example/api/v1/sync"] {
            let request = HttpRequest(method: plain.method, url: url, headers: plain.headers, body: plain.body)
            guard case .err(.url(let message)) = perform(request, transport) else {
                return XCTFail("\(url) must be refused in a release build")
            }
            XCTAssertTrue(message.contains("debug builds only"), message)
        }
        XCTAssertTrue(transport.requests.isEmpty, "nothing reached the transport")

        guard case .ok(let response) = perform(plain, transport, debugBuild: true) else {
            return XCTFail("a debug build sends plain HTTP")
        }
        XCTAssertEqual(response.status, 200)
        XCTAssertEqual(transport.requests.map { $0.url?.absoluteString }, ["http://127.0.0.1:10310/api/v1/sync"])
        // https in either build; other schemes in neither.
        guard case .ok = perform(post, transport) else { return XCTFail("https in a release build") }
        XCTAssertTrue(PlainHTTP.allows(URL(string: "https://x/")!, debugBuild: false))
        XCTAssertFalse(PlainHTTP.allows(URL(string: "ftp://x/")!, debugBuild: true))
    }

    func testTransportFailuresAreErrors() {
        let cases: [(Error, HttpResult)] = [
            (URLError(.timedOut), .err(.timeout)),
            (URLError(.unsupportedURL), .err(.url(URLError(.unsupportedURL).localizedDescription))),
            (URLError(.notConnectedToInternet), .err(.io(URLError(.notConnectedToInternet).localizedDescription))),
            (URLError(.cannotConnectToHost), .err(.io(URLError(.cannotConnectToHost).localizedDescription))),
        ]
        for (error, expected) in cases {
            XCTAssertEqual(perform(post, FakeTransport { _ in .failure(error) }), expected)
        }
    }

    func testInvalidURLsNeverReachTheTransport() {
        let transport = FakeTransport { _ in XCTFail("sent"); return .failure(URLError(.badURL)) }
        for url in ["not a url", "ftp://x/y", "/relative", ""] {
            let request = HttpRequest(method: "GET", url: url, headers: [], body: [])
            guard case .err(.url) = perform(request, transport) else { return XCTFail("\(url) must be a URL error") }
        }
        XCTAssertTrue(transport.requests.isEmpty)
    }
}
