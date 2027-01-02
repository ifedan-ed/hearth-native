// The desktop's shared types under names the Mac's views can use. The
// generated bindings call two of them State and Settings, which SwiftUI
// also names (@State, the Settings scene), so the views import DesktopKit
// and never HearthDesktop, and meet these names instead.

import HearthDesktop

public typealias SyncAccount = Account
public typealias SyncAccountStatus = AccountStatus
public typealias SyncReport = StatusReport
public typealias SyncTrayState = TrayState
public typealias SyncTrayView = TrayView
public typealias SyncActivityKind = ActivityKind
public typealias SyncDirection = Direction
public typealias SyncStopAction = StopAction
public typealias SyncFolderChoice = FolderChoice
public typealias SyncMassChange = MassChangeLine
public typealias SyncProblem = ProblemLine
public typealias SyncQr = Qr
public typealias SyncConflict = ConflictCopy
public typealias SyncDesktop = Desktop
