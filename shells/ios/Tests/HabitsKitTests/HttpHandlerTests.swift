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
    private func perform(_ request: HttpRequest, _ transport: FakeTransport) -> HttpResult {
        var result: HttpResult?
        HttpHandler(transport: transport).perform(request) { result = $0 }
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

        let get = HttpRequest(method: "GET", url: "http://127.0.0.1:10310/healthz", headers: [], body: [])
        _ = perform(get, transport)
        XCTAssertNil(transport.requests[1].httpBody)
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
