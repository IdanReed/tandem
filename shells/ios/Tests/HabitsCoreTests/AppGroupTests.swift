import Foundation
import HabitsCore
import XCTest

final class AppGroupTests: XCTestCase {
    private func profile(groups: [String]) -> Data {
        let entries = groups.map { "<string>\($0)</string>" }.joined()
        let xml = """
            <?xml version="1.0" encoding="UTF-8"?>
            <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
            <plist version="1.0"><dict>
            <key>Entitlements</key><dict>
            <key>com.apple.security.application-groups</key><array>\(entries)</array>
            <key>application-identifier</key><string>ABCDE12345.com.idanreed.habits.ABCDE12345</string>
            </dict></dict></plist>
            """
        // CMS envelope stand-in: binary bytes before and after the clear plist.
        return Data([0x30, 0x82, 0x0f, 0x00, 0x06, 0x09]) + Data(xml.utf8) + Data([0xa0, 0x82, 0x00])
    }

    func testSideStoreInfoPlistKeyWins() {
        let info: [String: Any] = ["ALTAppGroups": ["group.com.idanreed.habits.ABCDE12345"]]
        let id = AppGroup.resolve(infoDictionary: info, provisioningProfile: profile(groups: ["group.other"]))
        XCTAssertEqual(id, "group.com.idanreed.habits.ABCDE12345")
    }

    func testProvisioningProfileEntitlements() {
        let data = profile(groups: ["group.unrelated", "group.XTL-1A2B3C.com.idanreed.habits"])
        XCTAssertEqual(AppGroup.groups(fromProvisioningProfile: data).count, 2)
        let id = AppGroup.resolve(infoDictionary: [:], provisioningProfile: data)
        XCTAssertEqual(id, "group.XTL-1A2B3C.com.idanreed.habits")
    }

    func testFallsBackToRequestedID() {
        XCTAssertEqual(AppGroup.resolve(infoDictionary: nil, provisioningProfile: nil), AppGroup.requested)
        XCTAssertEqual(AppGroup.resolve(infoDictionary: [:], provisioningProfile: Data("junk".utf8)), AppGroup.requested)
    }
}
