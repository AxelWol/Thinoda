#import <XCTest/XCTest.h>

@interface ThinodaP1UITests : XCTestCase
@property(nonatomic, strong) XCUIApplication *app;
@property(nonatomic, copy) NSString *profile;
@end

@implementation ThinodaP1UITests

- (XCUIElement *)elementIn:(XCUIApplication *)app labels:(NSArray<NSString *> *)labels {
    XCUIElement *element = [[app descendantsMatchingType:XCUIElementTypeAny] matchingPredicate:
        [NSPredicate predicateWithFormat:@"label IN %@", labels]].firstMatch;
    XCTAssertTrue([element waitForExistenceWithTimeout:15], @"Missing control: %@", labels);
    return element;
}

- (void)tap:(XCUIElement *)element {
    // AccessKit elements have frames but UIKit can return an invalid (-1, -1) hit point.
    [[element coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.5)] tap];
}

- (void)setUp {
    [super setUp];
    self.continueAfterFailure = NO;
    XCUIDevice.sharedDevice.orientation = UIDeviceOrientationPortrait;
    self.profile = [NSTemporaryDirectory() stringByAppendingPathComponent:
        [@"ThinodaUITests-" stringByAppendingString:NSUUID.UUID.UUIDString]];
    NSString *config = [self.profile stringByAppendingPathComponent:@"config"];
    NSError *error = nil;
    XCTAssertTrue([NSFileManager.defaultManager createDirectoryAtPath:config
        withIntermediateDirectories:YES attributes:nil error:&error], @"%@", error);
    // Keep probes independent of user documents and leave room to edit on the phone.
    NSString *settings = @"language = 'english'\nshow_format_panel = false\nshow_topic_toolbar = false\n";
    XCTAssertTrue([settings writeToFile:[config stringByAppendingPathComponent:@"settings.toml"]
        atomically:YES encoding:NSUTF8StringEncoding error:&error], @"%@", error);
    self.app = [[XCUIApplication alloc] initWithBundleIdentifier:@"io.github.axelwol.thinoda"];
    self.app.launchEnvironment = @{@"THINODA_HOME": self.profile};
}

- (void)tearDown {
    [self.app terminate];
    XCUIDevice.sharedDevice.orientation = UIDeviceOrientationPortrait;
    NSError *error = nil;
    XCTAssertTrue([NSFileManager.defaultManager removeItemAtPath:self.profile error:&error], @"%@", error);
    [super tearDown];
}

- (void)capture:(NSString *)name {
    // UIKit can report foreground/orientation before its transition has finished.
    [NSThread sleepForTimeInterval:2];
    XCTAttachment *image = [XCTAttachment attachmentWithScreenshot:XCUIScreen.mainScreen.screenshot];
    image.name = name;
    image.lifetime = XCTAttachmentLifetimeKeepAlways;
    [self addAttachment:image];
}

- (void)backgroundApp {
    [XCUIDevice.sharedDevice pressButton:XCUIDeviceButtonHome];
    NSPredicate *background = [NSPredicate predicateWithBlock:^BOOL(id object, NSDictionary *bindings) {
        XCUIApplicationState state = [(XCUIApplication *)object state];
        return state == XCUIApplicationStateRunningBackground ||
            state == XCUIApplicationStateRunningBackgroundSuspended;
    }];
    XCTNSPredicateExpectation *expectation = [[XCTNSPredicateExpectation alloc]
        initWithPredicate:background object:self.app];
    XCTAssertEqual([XCTWaiter waitForExpectations:@[expectation] timeout:15], XCTWaiterResultCompleted,
        @"Unexpected app state after Home: %lu", (unsigned long)self.app.state);
    NSLog(@"THINODA_BACKGROUND_STATE=%lu", (unsigned long)self.app.state);
}

- (void)testRotationAndForeground {
    XCUIApplication *app = self.app;
    XCUIDevice.sharedDevice.orientation = UIDeviceOrientationPortrait;
    [app launch];
    XCTAssertTrue([app waitForState:XCUIApplicationStateRunningForeground timeout:45]);
    [self capture:@"portrait"];
    NSLog(@"THINODA_PORTRAIT_TREE\n%@", app.debugDescription);

    XCUIDevice.sharedDevice.orientation = UIDeviceOrientationLandscapeLeft;
    NSPredicate *landscape = [NSPredicate predicateWithBlock:^BOOL(id object, NSDictionary *bindings) {
        CGRect frame = [(XCUIApplication *)object frame];
        return frame.size.width > frame.size.height;
    }];
    [self expectationForPredicate:landscape evaluatedWithObject:app handler:nil];
    [self waitForExpectationsWithTimeout:15 handler:nil];
    [self capture:@"landscape"];

    [self backgroundApp];
    [app activate];
    XCTAssertTrue([app waitForState:XCUIApplicationStateRunningForeground timeout:15]);
    [self capture:@"foreground-after-home"];

    XCUIDevice.sharedDevice.orientation = UIDeviceOrientationPortrait;
    [self capture:@"portrait-after-rotation"];
}

- (void)testSoftwareKeyboardReturnAndSnapshotRecovery {
    XCUIApplication *app = self.app;
    XCUIDevice.sharedDevice.orientation = UIDeviceOrientationPortrait;
    [app launch];
    XCTAssertTrue([app waitForState:XCUIApplicationStateRunningForeground timeout:45]);
    [self capture:@"before-template-touch"];
    XCUIElement *template = [self elementIn:app labels:@[@"Mind Map", @"Mindmap"]];
    [[template coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.5)] doubleTap];
    [self capture:@"after-template-double-tap"];
    XCUIElement *canvas = [self elementIn:app labels:@[@"Mind map canvas"]];
    [[canvas coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.5)] doubleTap];
    [self capture:@"topic-edit-keyboard"];
    XCTAssertTrue([app.keyboards.firstMatch waitForExistenceWithTimeout:10]);
    XCUIElement *keyboardIntro = app.buttons[@"Continue"];
    if (keyboardIntro.exists) {
        [self tap:keyboardIntro];
    }
    NSString *title = @"Thinoda iOS QA";
    [app typeText:title];
    XCUIElement *editor = [self elementIn:app labels:@[@"Topic title"]];
    XCTAssertEqualObjects(editor.value, title);
    [self capture:@"edited-topic"];
    [app typeText:@"\n"];
    [self capture:@"topic-after-return"];
    XCTAssertFalse(editor.exists);
    XCUIElement *tab = [app.switches matchingPredicate:
        [NSPredicate predicateWithFormat:@"label ENDSWITH %@", title]].firstMatch;
    XCTAssertTrue([tab waitForExistenceWithTimeout:10]);

    XCUIDevice.sharedDevice.orientation = UIDeviceOrientationLandscapeLeft;
    [self capture:@"edited-map-landscape"];
    XCTAssertTrue(tab.exists);
    XCUIDevice.sharedDevice.orientation = UIDeviceOrientationPortrait;
    [self capture:@"edited-map-portrait"];

    // Wait for an ordinary on-disk snapshot, not an unimplemented suspension flush.
    NSPredicate *snapshotWritten = [NSPredicate predicateWithBlock:^BOOL(id object, NSDictionary *bindings) {
        NSError *error = nil;
        NSArray<NSString *> *paths = [NSFileManager.defaultManager subpathsOfDirectoryAtPath:self.profile error:&error];
        XCTAssertNotNil(paths, @"%@", error);
        for (NSString *path in paths) {
            if (![path.pathExtension isEqualToString:@"json"] ||
                ![path.stringByDeletingLastPathComponent.lastPathComponent isEqualToString:@"docs"]) {
                continue;
            }
            NSData *data = [NSData dataWithContentsOfFile:[self.profile stringByAppendingPathComponent:path]];
            if (data == nil) {
                continue;
            }
            NSDictionary *snapshot = [NSJSONSerialization JSONObjectWithData:data options:0 error:&error];
            XCTAssertNotNil(snapshot, @"%@", error);
            if ([snapshot[@"meta"][@"title"] isEqualToString:title]) {
                return YES;
            }
        }
        return NO;
    }];
    [self expectationForPredicate:snapshotWritten evaluatedWithObject:app handler:nil];
    [self waitForExpectationsWithTimeout:15 handler:nil];

    [self backgroundApp];
    [app activate];
    XCTAssertTrue([app waitForState:XCUIApplicationStateRunningForeground timeout:15]);
    XCTAssertTrue([tab waitForExistenceWithTimeout:10]);
    [self capture:@"edited-map-after-foreground"];

    [self backgroundApp];
    [app terminate];
    [app launch];
    XCTAssertTrue([app waitForState:XCUIApplicationStateRunningForeground timeout:45]);
    XCUIElement *restore = [self elementIn:app labels:@[@"Restore All"]];
    [self capture:@"snapshot-recovery-offered"];
    [self tap:restore];
    XCTAssertTrue([tab waitForExistenceWithTimeout:10]);
    [self capture:@"snapshot-restored"];
}

- (void)testHomeScreenIcon {
    [self.app launch];
    XCTAssertTrue([self.app waitForState:XCUIApplicationStateRunningForeground timeout:45]);
    [XCUIDevice.sharedDevice pressButton:XCUIDeviceButtonHome];
    XCUIApplication *springboard = [[XCUIApplication alloc] initWithBundleIdentifier:@"com.apple.springboard"];
    XCUIElement *icon = springboard.icons[@"Thinoda P1"];
    for (NSInteger page = 0; page < 3 && !icon.exists; page++) {
        [springboard swipeLeft];
    }
    XCTAssertTrue([icon waitForExistenceWithTimeout:10]);
    [self capture:@"home-screen-icon"];
    [[springboard coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.6)] pressForDuration:1.5];
    [self tap:[self elementIn:springboard labels:@[@"Edit", @"Bearbeiten"]]];
    [self tap:[self elementIn:springboard labels:@[@"Customize", @"Anpassen"]]];
    NSArray<NSArray<NSString *> *> *modes = @[
        @[@"Default", @"Light", @"Standard"],
        @[@"Dark", @"Dunkel"],
        @[@"Tinted", @"Eingef\u00e4rbt", @"Get\u00f6nt"]
    ];
    NSMutableArray<NSString *> *labels = [NSMutableArray array];
    for (NSArray<NSString *> *mode in modes) {
        [labels addObjectsFromArray:mode];
    }
    [labels addObjectsFromArray:@[@"Clear", @"Transparent"]];
    XCUIElement *selected = [springboard.buttons matchingPredicate:
        [NSPredicate predicateWithFormat:@"selected == YES AND label IN %@", labels]].firstMatch;
    XCTAssertTrue([selected waitForExistenceWithTimeout:10]);
    NSString *original = selected.label;
    NSArray<NSString *> *captures = @[@"home-icon-any", @"home-icon-dark", @"home-icon-tinted"];
    @try {
        for (NSUInteger i = 0; i < modes.count; i++) {
            XCUIElement *mode = [self elementIn:springboard labels:modes[i]];
            [self tap:mode];
            XCTAssertTrue(mode.selected);
            XCTAssertTrue(icon.exists);
            [self capture:captures[i]];
        }
    } @finally {
        [self tap:[self elementIn:springboard labels:@[original]]];
        [XCUIDevice.sharedDevice pressButton:XCUIDeviceButtonHome];
        [XCUIDevice.sharedDevice pressButton:XCUIDeviceButtonHome];
    }
}

@end
