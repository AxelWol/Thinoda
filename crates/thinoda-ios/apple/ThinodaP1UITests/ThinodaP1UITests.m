#import <XCTest/XCTest.h>

@interface ThinodaP1UITests : XCTestCase
@property(nonatomic, strong) XCUIApplication *app;
@property(nonatomic, copy) NSString *profile;
@end

@implementation ThinodaP1UITests

- (XCUIElement *)elementIn:(XCUIApplication *)app labels:(NSArray<NSString *> *)labels {
    XCUIElement *element = [[app descendantsMatchingType:XCUIElementTypeAny] matchingPredicate:
        [NSPredicate predicateWithFormat:@"label IN %@", labels]].firstMatch;
    XCTAssertTrue([element waitForExistenceWithTimeout:15], @"Missing control: %@\n%@",
        labels, app.debugDescription);
    return element;
}

- (void)tap:(XCUIElement *)element {
    // AccessKit elements have frames but UIKit can return an invalid (-1, -1) hit point.
    [[element coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.5)] tap];
}

// Slow simulators can drop a coordinate tap during a busy frame; retry until `expected` appears.
- (void)tap:(XCUIElement *)element doubleTap:(BOOL)twice until:(XCUIElement *)expected {
    for (int attempt = 0; attempt < 3; attempt++) {
        XCUICoordinate *point = [element coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.5)];
        twice ? [point doubleTap] : [point tap];
        if ([expected waitForExistenceWithTimeout:10]) {
            return;
        }
    }
    XCTFail(@"%@ did not appear", expected);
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

- (BOOL)snapshotHasTitle:(NSString *)title {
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
        if ([snapshot[@"meta"][@"title"] containsString:title]) {
            return YES;
        }
    }
    return NO;
}

// Creates a mind map whose root topic is `title`, committed with Return.
- (XCUIElement *)createMapTitled:(NSString *)title {
    XCUIApplication *app = self.app;
    [app launch];
    XCTAssertTrue([app waitForState:XCUIApplicationStateRunningForeground timeout:45]);
    XCUIElement *template = [self elementIn:app labels:@[@"Mind Map", @"Mindmap"]];
    XCUIElement *canvas = [[app descendantsMatchingType:XCUIElementTypeAny] matchingPredicate:
        [NSPredicate predicateWithFormat:@"label == %@", @"Mind map canvas"]].firstMatch;
    [self tap:template doubleTap:YES until:canvas];
    [self tap:canvas doubleTap:YES until:app.keyboards.firstMatch];
    XCUIElement *keyboardIntro = app.buttons[@"Continue"];
    if (keyboardIntro.exists) {
        [self tap:keyboardIntro];
    }
    [app typeText:[title stringByAppendingString:@"\n"]];
    XCUIElement *tab = [app.switches matchingPredicate:
        [NSPredicate predicateWithFormat:@"label ENDSWITH %@", title]].firstMatch;
    // The iPad 27.2 simulator has taken over 10 s to commit the first edit after a cold launch.
    XCTAssertTrue([tab waitForExistenceWithTimeout:30]);
    return tab;
}

- (void)relaunchAndRestore:(XCUIElement *)tab name:(NSString *)name {
    XCUIApplication *app = self.app;
    [app launch];
    XCTAssertTrue([app waitForState:XCUIApplicationStateRunningForeground timeout:45]);
    XCTAssertFalse(tab.exists);
    XCUIElement *restore = [self elementIn:app labels:@[@"Restore All"]];
    [self capture:[name stringByAppendingString:@"-recovery-offered"]];
    [self tap:restore doubleTap:NO until:tab];
    [self capture:[name stringByAppendingString:@"-restored"]];
}

// R1 (§11): an edit made immediately before Home survives a kill in the background.
- (void)testR1BackgroundFlushRecoversImmediateEdit {
    XCUIApplication *app = self.app;
    NSString *title = @"R1 before";
    [self createMapTitled:title];
    XCTAssertTrue([self waitForSnapshotTitle:title timeout:15]);
    // Edit again and press Home inside the 2 s idle interval of the ordinary snapshot.
    NSString *edited = @"R1 flushed on Home";
    XCUIElement *canvas = [self elementIn:app labels:@[@"Mind map canvas"]];
    [[canvas coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.5)] doubleTap];
    XCTAssertTrue([app.keyboards.firstMatch waitForExistenceWithTimeout:10]);
    [app typeText:[@"" stringByPaddingToLength:20 withString:XCUIKeyboardKeyDelete startingAtIndex:0]];
    [app typeText:[edited stringByAppendingString:@"\n"]];
    NSDate *committed = NSDate.date;
    BOOL before = [self snapshotHasTitle:edited];
    [XCUIDevice.sharedDevice pressButton:XCUIDeviceButtonHome];
    NSTimeInterval home = -committed.timeIntervalSinceNow;
    NSTimeInterval appeared = -1;
    while (-committed.timeIntervalSinceNow < 10) {
        if ([self snapshotHasTitle:edited]) {
            appeared = -committed.timeIntervalSinceNow;
            break;
        }
        [NSThread sleepForTimeInterval:0.05];
    }
    // Simulator apps keep ticking in the background, so the idle timer also saves the edit later;
    // the Suspended flush is identified by a snapshot that appears together with the Home press.
    NSLog(@"THINODA_R1_SNAPSHOT_BEFORE_HOME=%d HOME_AT=%.2f SNAPSHOT_AT=%.2f HOME_TO_SNAPSHOT=%.2f",
        before, home, appeared, appeared - home);
    XCTAssertFalse(before, @"The ordinary snapshot won the race; R1 did not exercise the flush");
    XCTAssertGreaterThanOrEqual(appeared, 0, @"The edit never reached the recovery store");
    [app terminate];
    XCUIElement *tab = [app.switches matchingPredicate:
        [NSPredicate predicateWithFormat:@"label CONTAINS %@", edited]].firstMatch;
    [self relaunchAndRestore:tab name:@"r1"];
}

- (BOOL)waitForSnapshotTitle:(NSString *)title timeout:(NSTimeInterval)timeout {
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:timeout];
    while (deadline.timeIntervalSinceNow > 0) {
        if ([self snapshotHasTitle:title]) {
            return YES;
        }
        [NSThread sleepForTimeInterval:0.25];
    }
    return NO;
}

- (XCUIElement *)menuItem:(NSString *)label {
    // Menu rows may append a shortcut hint, e.g. "Save ⌘S"; never match "Save As…"/"Save All".
    NSPredicate *match = [NSPredicate predicateWithFormat:
        @"label == %@ OR (label BEGINSWITH %@ AND NOT label BEGINSWITH %@ AND NOT label BEGINSWITH %@)",
        label, [label stringByAppendingString:@" "], [label stringByAppendingString:@" As"],
        [label stringByAppendingString:@" All"]];
    XCUIElement *item = [[self.app descendantsMatchingType:XCUIElementTypeAny]
        matchingPredicate:match].firstMatch;
    XCTAssertTrue([item waitForExistenceWithTimeout:10], @"Missing menu item %@\n%@",
        label, self.app.debugDescription);
    return item;
}

// Main Menu > File drill-down rows must be native AX elements (no popup nesting under the anchor).
- (void)openFileMenu {
    [self tap:[self elementIn:self.app labels:@[@"Main Menu"]]];
    XCUIElement *file = [self menuItem:@"File"];
    [self capture:@"p2-main-menu"];
    [self tap:file];
    XCTAssertTrue([[self menuItem:@"Back"] waitForExistenceWithTimeout:10]);
}

- (void)waitUntilClean:(XCUIElement *)tab {
    NSPredicate *clean = [NSPredicate predicateWithBlock:^BOOL(id object, NSDictionary *bindings) {
        return tab.exists && ![tab.label hasPrefix:@"• "];
    }];
    XCTNSPredicateExpectation *saved = [[XCTNSPredicateExpectation alloc]
        initWithPredicate:clean object:nil];
    XCTAssertEqual([XCTWaiter waitForExpectations:@[saved] timeout:30], XCTWaiterResultCompleted,
        @"Save did not clear the dirty tab: %@", self.app.debugDescription);
}

// Relaunch, reopen the saved document through File > Open Recent and require a clean tab.
- (void)reopenSaved:(NSString *)title name:(NSString *)name {
    XCUIApplication *app = self.app;
    [app terminate];
    [app launch];
    XCTAssertTrue([app waitForState:XCUIApplicationStateRunningForeground timeout:45]);
    XCUIElement *tab = [app.switches matchingPredicate:
        [NSPredicate predicateWithFormat:@"label ENDSWITH %@", title]].firstMatch;
    [self elementIn:app labels:@[@"Main Menu"]];
    XCTAssertFalse(tab.exists, @"The saved tab survived termination; reopen would not be exercised");
    [self openFileMenu];
    [self tap:[self menuItem:@"Open Recent"]];
    XCUIElement *recent = [[app descendantsMatchingType:XCUIElementTypeButton] matchingPredicate:
        [NSPredicate predicateWithFormat:@"label CONTAINS %@", title]].firstMatch;
    XCTAssertTrue([recent waitForExistenceWithTimeout:10], @"%@", app.debugDescription);
    [self capture:[name stringByAppendingString:@"-open-recent"]];
    [self tap:recent doubleTap:NO until:tab];
    XCTAssertFalse([tab.label hasPrefix:@"• "], @"%@", tab.label);
    NSLog(@"THINODA_P2_REOPENED=%@", tab.label);
    [self capture:[name stringByAppendingString:@"-reopened"]];
}

- (void)testP2LocalSaveThroughMenu {
    NSString *title = @"P2 local save";
    XCUIElement *tab = [self createMapTitled:title];
    XCTAssertTrue([tab.label hasPrefix:@"• "], @"%@", tab.label);
    [self openFileMenu];
    XCUIElement *save = [self menuItem:@"Save"];
    [self capture:@"p2-save-menu"];
    [self tap:save];
    [self waitUntilClean:tab];
    [self capture:@"p2-local-saved"];
    [self reopenSaved:title name:@"p2-menu"];
}

// Hardware-keyboard Command-S reaches egui through the UIKit pressesBegan bridge.
- (void)testP2LocalSaveWithCommandS {
    NSString *title = @"P2 command save";
    XCUIElement *tab = [self createMapTitled:title];
    XCTAssertTrue([tab.label hasPrefix:@"• "], @"%@", tab.label);
    [self.app typeKey:@"s" modifierFlags:XCUIKeyModifierCommand];
    [self waitUntilClean:tab];
    [self capture:@"p2-command-saved"];
    [self reopenSaved:title name:@"p2-command"];
}

- (void)launchBridgeProbe:(NSString *)mode {
    self.app.launchEnvironment = @{
        @"THINODA_HOME": self.profile,
        @"THINODA_IOS_SIM_PROBE": mode
    };
    [self.app launch];
    NSString *report = [self.profile stringByAppendingPathComponent:@"p2-probe.txt"];
    NSPredicate *written = [NSPredicate predicateWithBlock:^BOOL(id object, NSDictionary *bindings) {
        return [NSFileManager.defaultManager fileExistsAtPath:report];
    }];
    XCTNSPredicateExpectation *expected = [[XCTNSPredicateExpectation alloc]
        initWithPredicate:written object:nil];
    XCTAssertEqual([XCTWaiter waitForExpectations:@[expected] timeout:45], XCTWaiterResultCompleted);
    NSError *error = nil;
    NSString *result = [NSString stringWithContentsOfFile:report encoding:NSUTF8StringEncoding error:&error];
    NSString *expectedReport = [NSString stringWithFormat:@"%@: Ok(())\n", mode];
    XCTAssertEqualObjects(result, expectedReport, @"%@", error);
}

- (void)testP2PasteboardRepresentations {
    [self launchBridgeProbe:@"clipboard"];
    [self capture:@"p2-pasteboard-roundtrip"];
}

- (void)waitForPickerResult:(NSString *)expected {
    NSString *path = [self.profile stringByAppendingPathComponent:@"p2-picker.txt"];
    NSString *line = [expected stringByAppendingString:@"\n"];
    NSPredicate *written = [NSPredicate predicateWithBlock:^BOOL(id object, NSDictionary *bindings) {
        NSString *result = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:nil];
        return [result isEqualToString:line];
    }];
    XCTNSPredicateExpectation *completion = [[XCTNSPredicateExpectation alloc]
        initWithPredicate:written object:nil];
    XCTAssertEqual([XCTWaiter waitForExpectations:@[completion] timeout:45], XCTWaiterResultCompleted,
        @"Missing native picker callback: %@", expected);
}

- (void)testP2LocalDocumentOpensDirectly {
    // Seed affinity-diagram.thinoda into this simulator app's Documents first; it must open without a copy.
    [self launchBridgeProbe:@"open"];
    XCUIElement *browse = [self.app.tabBars.buttons matchingPredicate:
        [NSPredicate predicateWithFormat:@"label IN %@", @[@"Browse", @"Durchsuchen"]]].firstMatch;
    if ([browse waitForExistenceWithTimeout:2]) {
        [self tap:browse];
    }
    [self capture:@"p2-files-locations"];
    XCUIElement *local = [self elementIn:self.app labels:
        @[@"On My iPhone", @"On My iPad", @"Auf meinem iPhone", @"Auf meinem iPad"]];
    [self tap:local];
    XCUIElement *folder = [self.app.cells matchingPredicate:
        [NSPredicate predicateWithFormat:@"label BEGINSWITH %@", @"Thinoda P1,"]].firstMatch;
    XCTAssertTrue([folder waitForExistenceWithTimeout:15], @"%@", self.app.debugDescription);
    XCUIElement *file = [self.app.cells matchingPredicate:
        [NSPredicate predicateWithFormat:@"label CONTAINS %@", @"affinity-diagram"]].firstMatch;
    [folder tap];
    [self capture:@"p2-files-documents"];
    XCTAssertTrue([file waitForExistenceWithTimeout:15], @"%@", self.app.debugDescription);
    [self tap:file];
    XCUIElement *open = [self.app.navigationBars.buttons matchingPredicate:
        [NSPredicate predicateWithFormat:@"label IN %@", @[@"Open", @"Öffnen"]]].firstMatch;
    if ([open waitForExistenceWithTimeout:2]) {
        [self tap:open];
    }
    XCTAssertTrue([self.app.navigationBars.firstMatch waitForNonExistenceWithTimeout:15]);
    [self waitForPickerResult:@"open: completed"];
    [self elementIn:self.app labels:@[@"Mind map canvas"]];
    [self capture:@"p2-files-opened-local"];
}

// A project outside the app container opens in place and Command-S writes back to the original.
- (void)testP2OpenInPlaceSave {
    // Seed "On My iPhone/Thinoda In Place/P2 in place.thinoda" in Files' local storage first.
    NSString *title = @"P2 in place";
    [self launchBridgeProbe:@"open"];
    XCUIElement *browse = [self.app.tabBars.buttons matchingPredicate:
        [NSPredicate predicateWithFormat:@"label IN %@", @[@"Browse", @"Durchsuchen"]]].firstMatch;
    if ([browse waitForExistenceWithTimeout:2]) {
        [self tap:browse];
    }
    [self tap:[self elementIn:self.app labels:
        @[@"On My iPhone", @"On My iPad", @"Auf meinem iPhone", @"Auf meinem iPad"]]];
    XCUIElement *folder = [self.app.cells matchingPredicate:
        [NSPredicate predicateWithFormat:@"label BEGINSWITH %@", @"Thinoda In Place,"]].firstMatch;
    XCTAssertTrue([folder waitForExistenceWithTimeout:15], @"%@", self.app.debugDescription);
    [folder tap];
    XCUIElement *file = [self.app.cells matchingPredicate:
        [NSPredicate predicateWithFormat:@"label CONTAINS %@", title]].firstMatch;
    XCTAssertTrue([file waitForExistenceWithTimeout:15], @"%@", self.app.debugDescription);
    [self capture:@"p2-in-place-files"];
    [self tap:file];
    XCUIElement *open = [self.app.navigationBars.buttons matchingPredicate:
        [NSPredicate predicateWithFormat:@"label IN %@", @[@"Open", @"Öffnen"]]].firstMatch;
    if ([open waitForExistenceWithTimeout:2]) {
        [self tap:open];
    }
    XCTAssertTrue([self.app.navigationBars.firstMatch waitForNonExistenceWithTimeout:15]);
    [self waitForPickerResult:@"open: completed"];
    XCUIElement *tab = [self.app.switches matchingPredicate:
        [NSPredicate predicateWithFormat:@"label ENDSWITH %@", title]].firstMatch;
    XCTAssertTrue([tab waitForExistenceWithTimeout:15], @"%@", self.app.debugDescription);
    XCTAssertFalse([tab.label hasPrefix:@"• "], @"%@", tab.label);
    XCUIElement *canvas = [self elementIn:self.app labels:@[@"Mind map canvas"]];
    [self tap:canvas doubleTap:YES until:self.app.keyboards.firstMatch];
    [self.app typeText:[@"" stringByPaddingToLength:20 withString:XCUIKeyboardKeyDelete startingAtIndex:0]];
    [self.app typeText:@"Edited in place\n"];
    NSPredicate *dirty = [NSPredicate predicateWithFormat:@"label BEGINSWITH %@", @"• "];
    XCTNSPredicateExpectation *edited = [[XCTNSPredicateExpectation alloc]
        initWithPredicate:dirty object:tab];
    XCTAssertEqual([XCTWaiter waitForExpectations:@[edited] timeout:30], XCTWaiterResultCompleted);
    [self.app typeKey:@"s" modifierFlags:XCUIKeyModifierCommand];
    [self waitUntilClean:tab];
    [self capture:@"p2-in-place-saved"];
    // Reopen from recents through the stored bookmark, without the picker probe.
    self.app.launchEnvironment = @{@"THINODA_HOME": self.profile};
    [self reopenSaved:title name:@"p2-in-place"];
}

- (void)testP2FilesPickerCancellation {
    [self launchBridgeProbe:@"open"];
    XCUIElement *cancel = self.app.navigationBars.buttons[@"Cancel"].firstMatch;
    XCTAssertTrue([cancel waitForExistenceWithTimeout:20], @"%@", self.app.debugDescription);
    [self capture:@"p2-files-open-picker"];
    [self tap:cancel];
    XCTAssertTrue([cancel waitForNonExistenceWithTimeout:15]);
    [self waitForPickerResult:@"open: cancelled"];
    XCTAssertEqual(self.app.state, XCUIApplicationStateRunningForeground);
    [self capture:@"p2-files-open-cancelled"];
}

- (void)testP2ExportPickerCancellation {
    [self launchBridgeProbe:@"export"];
    XCUIElement *navigation = self.app.navigationBars.firstMatch;
    XCTAssertTrue([navigation waitForExistenceWithTimeout:20], @"%@", self.app.debugDescription);
    [self capture:@"p2-files-export-picker"];
    // The phone's export sheet has no visible Cancel after its provider loads.
    XCUICoordinate *top = [navigation coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.1)];
    XCUICoordinate *bottom = [self.app coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.85)];
    [top pressForDuration:0.1 thenDragToCoordinate:bottom];
    XCTAssertTrue([navigation waitForNonExistenceWithTimeout:15]);
    [self waitForPickerResult:@"export: cancelled"];
    XCTAssertEqual(self.app.state, XCUIApplicationStateRunningForeground);
    [self capture:@"p2-files-export-cancelled"];
}

- (void)testP2ExportPickerCompletes {
    [self launchBridgeProbe:@"export"];
    XCUIElement *save = [self.app.navigationBars.buttons matchingPredicate:
        [NSPredicate predicateWithFormat:@"label IN %@", @[@"Save", @"Sichern"]]].firstMatch;
    XCTAssertTrue([save waitForExistenceWithTimeout:20], @"%@", self.app.debugDescription);
    [self tap:save];
    XCUIElement *keepBoth = [self.app.buttons matchingPredicate:
        [NSPredicate predicateWithFormat:@"label IN %@", @[@"Keep Both", @"Beide behalten"]]].firstMatch;
    if ([keepBoth waitForExistenceWithTimeout:3]) {
        [self tap:keepBoth];
    }
    XCTAssertTrue([save waitForNonExistenceWithTimeout:20], @"%@", self.app.debugDescription);
    XCTAssertTrue([self.app.navigationBars.firstMatch waitForNonExistenceWithTimeout:20],
        @"%@", self.app.debugDescription);
    [self waitForPickerResult:@"export: completed"];
    XCTAssertEqual(self.app.state, XCUIApplicationStateRunningForeground);
    [self capture:@"p2-files-export-completed"];
}

// R2 (§11): a foreground kill loses at most the 5 s bound proposed for P2.
- (void)testR2ForegroundKillLosesAtMostFiveSeconds {
    NSString *title = @"R2 foreground kill";
    XCUIElement *tab = [self createMapTitled:title];
    [NSThread sleepForTimeInterval:5];
    XCTAssertEqual(self.app.state, XCUIApplicationStateRunningForeground);
    XCTAssertTrue([self snapshotHasTitle:title], @"No snapshot within 5 s of the edit");
    [self.app terminate];
    [self relaunchAndRestore:tab name:@"r2"];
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
    [self tap:restore doubleTap:NO until:tab];
    [self capture:@"snapshot-restored"];
}

// §24: a selected text-capable object owns the keyboard; typing seeds an edit and Return commits.
- (void)testTextInputFollowsSelection {
    XCUIApplication *app = self.app;
    [self createMapTitled:@"Select root"];
    // The committed root stays selected, so the keyboard stays up without another double-tap.
    XCUIElement *keyboard = app.keyboards.firstMatch;
    XCTAssertTrue([keyboard waitForExistenceWithTimeout:10], @"%@", app.debugDescription);
    XCUIElement *editor = [[app descendantsMatchingType:XCUIElementTypeAny] matchingPredicate:
        [NSPredicate predicateWithFormat:@"label == %@", @"Topic title"]].firstMatch;
    XCTAssertFalse(editor.exists, @"Selection alone must not open the title editor");
    [self capture:@"text-input-selection-keyboard"];

    [app typeText:@"Seeded\n"];
    XCUIElement *seeded = [app.switches matchingPredicate:
        [NSPredicate predicateWithFormat:@"label ENDSWITH %@", @"Seeded"]].firstMatch;
    XCTAssertTrue([seeded waitForExistenceWithTimeout:30], @"%@", app.debugDescription);
    XCTAssertTrue(keyboard.exists, @"Commit keeps the selection and its keyboard");
    [self capture:@"text-input-seeded-commit"];

    // Hardware characters seed the edit through the same UIKeyInput path. The headless
    // simulator drops XCTest's hardware Return, Escape and Delete before any app responder
    // sees them, so the edit is committed with the software Return; hardware Return,
    // Shift-Return, Escape and Backspace are physical-device checks (§24).
    [app typeKey:@"H" modifierFlags:0];
    [app typeKey:@"w" modifierFlags:0];
    XCUIElement *hardwareEdit = [[app descendantsMatchingType:XCUIElementTypeAny] matchingPredicate:
        [NSPredicate predicateWithFormat:@"label == %@ AND value BEGINSWITH %@", @"Topic title", @"Hw"]].firstMatch;
    XCTAssertTrue([hardwareEdit waitForExistenceWithTimeout:30], @"%@", app.debugDescription);
    [app typeText:@"x\n"];
    XCUIElement *hardware = [app.switches matchingPredicate:
        [NSPredicate predicateWithFormat:@"label ENDSWITH %@", @"Hwx"]].firstMatch;
    XCTAssertTrue([hardware waitForExistenceWithTimeout:30], @"%@", app.debugDescription);
    XCTAssertFalse(editor.exists, @"Return must commit the edit");

    // Tapping empty canvas clears the selection and resigns the keyboard. The top strip stays
    // clear of the phone's expanded board toolbar and the panel rail.
    XCUIElement *canvas = [self elementIn:app labels:@[@"Mind map canvas"]];
    [[canvas coordinateWithNormalizedOffset:CGVectorMake(0.5, 0.05)] tap];
    NSPredicate *gone = [NSPredicate predicateWithFormat:@"exists == NO"];
    XCTNSPredicateExpectation *hidden = [[XCTNSPredicateExpectation alloc]
        initWithPredicate:gone object:keyboard];
    XCTAssertEqual([XCTWaiter waitForExpectations:@[hidden] timeout:10], XCTWaiterResultCompleted,
        @"Deselect left the keyboard up: %@", app.debugDescription);
    [self capture:@"text-input-deselected"];
}

// Portrait phones open one inspector tab from the right rail and close it again.
- (void)testCompactInspectorRail {
    XCUIApplication *app = self.app;
    [self createMapTitled:@"Rail QA"];
    XCTSkipIf(app.frame.size.width >= 600, @"Wide layouts keep the header panel toggles.");
    [self capture:@"rail-closed"];
    XCUIElement *close = [[app descendantsMatchingType:XCUIElementTypeAny] matchingPredicate:
        [NSPredicate predicateWithFormat:@"label == %@", @"Close panel"]].firstMatch;
    [self tap:[self elementIn:app labels:@[@"Data panel"]] doubleTap:NO until:close];
    [self capture:@"rail-data-open"];
    [self tap:[self elementIn:app labels:@[@"Style panel"]]];
    [self capture:@"rail-style-open"];
    [self tap:close];
    NSPredicate *gone = [NSPredicate predicateWithFormat:@"exists == NO"];
    [self expectationForPredicate:gone evaluatedWithObject:close handler:nil];
    [self waitForExpectationsWithTimeout:10 handler:nil];
    [self capture:@"rail-closed-again"];
}

// P4c: File > Move to New Window opens the document in its own iPad scene.
- (void)testP4cMoveDocumentToNewWindow {
    XCUIApplication *app = self.app;
    XCTSkipIf(UIDevice.currentDevice.userInterfaceIdiom != UIUserInterfaceIdiomPad,
        @"iPhone keeps a single window.");
    NSString *title = @"P4c window";
    XCUIElement *tab = [self createMapTitled:title];
    NSUInteger before = app.windows.count;
    [self openFileMenu];
    XCUIElement *move = [self menuItem:@"Move to New Window"];
    XCTAssertTrue(move.isEnabled, @"%@", app.debugDescription);
    [self capture:@"p4c-file-menu"];
    [self tap:move];
    // The moved tab leaves the main window for a second scene window. eframe
    // only attaches AccessKit to the root window, so the new window's content
    // is verified by screenshot rather than by the accessibility tree.
    NSPredicate *moved = [NSPredicate predicateWithBlock:^BOOL(id object, NSDictionary *bindings) {
        return app.windows.count > before && !tab.exists;
    }];
    XCTNSPredicateExpectation *opened = [[XCTNSPredicateExpectation alloc]
        initWithPredicate:moved object:nil];
    XCTWaiterResult result = [XCTWaiter waitForExpectations:@[opened] timeout:30];
    [self capture:@"p4c-new-window"];
    XCTAssertEqual(result, XCTWaiterResultCompleted,
        @"The document did not move to a second window: %@", app.debugDescription);
    NSLog(@"THINODA_P4C_WINDOWS before=%lu after=%lu", (unsigned long)before,
        (unsigned long)app.windows.count);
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
