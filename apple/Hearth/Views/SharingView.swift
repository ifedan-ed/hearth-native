// Sharing one file or folder: its links (each with its role, password and
// end date), the people it is shared with (role, may share on), adding
// someone, and a copy sent through the system's share sheet.

import HearthCore
import HearthKit
import SwiftUI

struct SharingView: View {
    @State var model: SharingModel
    let files: FilesModel
    /// Handed in (a sheet's content).
    let presenter: Presenter
    @Environment(\.colours) private var colours
    @State private var find = ""
    @State private var newRole = ShareRole.view
    @State private var copy: URL?
    @State private var fetching = false
    /// The password of the link about to be made, where the rules ask one.
    @State private var newPassword = ""

    var body: some View {
        ScrollViewReader { proxy in
            form
                // The people found are listed under the field. With a link
                // above it the field sits low on a phone, and the list came
                // up behind the keyboard: nothing seemed to be found. The
                // field goes to the top as soon as there is someone to show.
                .onChange(of: model.found.count) { _, count in
                    guard count > 0 else { return }
                    withAnimation { proxy.scrollTo(Self.findRow, anchor: .top) }
                }
        }
    }

    /// The Add people field's row, to scroll to.
    private static let findRow = "sharing.find.row"

    private var form: some View {
        Form {
            // Each link in a section of its own: its address, what it
            // allows, its password and its end belong together.
            ForEach(Array(model.links.enumerated()), id: \.element.id) { i, link in
                Section(SharingModel.heading(link)) { LinkRows(model: model, link: link, index: i) }
            }
            if model.rules.allowed { Section { createLink } }
            Section("People") { peopleSection }
            if !model.entry.isDir {
                Section { sendCopy }
            }
            if let error = model.error {
                Text(error)
                    .foregroundStyle(Color(colours.danger))
                    .accessibilityIdentifier("sharing.error")
            }
        }
        .formStyle(.grouped)
        .navigationTitle(model.entry.name)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Done") { presenter.sharing = nil }
                    .accessibilityIdentifier("sharing.done")
            }
        }
        .disabled(model.busy && !model.loaded)
        .task { await model.load() }
    }

    /// A new link, beside those there are: each has its own address and
    /// starts as Can view, as on the web and Android. Where the
    /// organisation asks a password of every link, it is typed first.
    @ViewBuilder private var createLink: some View {
        let asked = model.rules.password
        if asked {
            // In sight and plain, as a link's own password field (LinkRows).
            TextField("Password", text: $newPassword)
                .autocorrectionDisabled()
                #if os(iOS)
                .textInputAutocapitalization(.never)
                .keyboardType(.asciiCapable)
                #endif
                .accessibilityIdentifier("sharing.newpassword")
        }
        Button("Create link", systemImage: "link.badge.plus") {
            let password = asked ? newPassword : nil
            Task {
                await model.makeLink(password: password)
                if model.error == nil { newPassword = "" }
            }
        }
            .disabled(!model.entry.mayShare || model.busy || (asked && newPassword.trimmingCharacters(in: .whitespaces).isEmpty))
            .accessibilityIdentifier("sharing.createlink")
    }

    @ViewBuilder private var peopleSection: some View {
        ForEach(model.people, id: \.id) { s in
            // Two rows: with both controls in one, a touch on the words
            // "May share on" opened the role's menu.
            Group {
                Picker(s.withName, selection: Binding(get: { s.role }, set: { r in Task { await model.setRole(s, r) } })) {
                    ForEach(model.personRoles + (s.role == .custom ? [.custom] : []), id: \.self) {
                        Text(SharingModel.name($0)).tag($0)
                    }
                }
                .listRowSeparator(.hidden, edges: .bottom)
                .accessibilityIdentifier("sharing.person.\(s.withName)")
                Toggle("May share on", isOn: Binding(get: { s.reshare }, set: { on in Task { await model.setReshare(s, on) } }))
                    .font(.footnote)
                    .accessibilityIdentifier("sharing.reshare.\(s.withName)")
            }
            .swipeActions {
                Swipe.delete("Remove") { Task { await model.stop(s) } }
            }
            .contextMenu {
                Button("Stop sharing", role: .destructive) { Task { await model.stop(s) } }
            }
        }
        if model.entry.mayShare {
            TextField("Add people", text: $find)
                .autocorrectionDisabled()
                #if os(iOS)
                // A person's name (or address): .emailAddress made iOS
                // take the field for a sign-in and offer passwords.
                .textContentType(.name)
                .textInputAutocapitalization(.never)
                #endif
                .onChange(of: find) { model.find(find) }
                .accessibilityIdentifier("sharing.find")
                .id(Self.findRow)
            if !model.found.isEmpty {
                Picker("Role", selection: $newRole) {
                    ForEach(model.personRoles, id: \.self) { Text(SharingModel.name($0)).tag($0) }
                }
                ForEach(model.found, id: \.name) { who in
                    Button {
                        find = ""
                        Task { await model.add(who, role: newRole) }
                    } label: {
                        VStack(alignment: .leading) {
                            Text(who.name)
                            if !who.sub.isEmpty {
                                Text(who.sub).font(.footnote).foregroundStyle(Color(colours.muted))
                            }
                        }
                    }
                    .accessibilityIdentifier("sharing.found.\(who.name)")
                }
            }
        }
    }

    /// A copy of the file through the system's share sheet (AirDrop, Mail,
    /// Messages): fetched first, then offered.
    @ViewBuilder private var sendCopy: some View {
        if let copy {
            ShareLink(item: copy) { Label("Send a copy", systemImage: "square.and.arrow.up") }
                .accessibilityIdentifier("sharing.sendcopy")
        } else {
            Button {
                fetching = true
                Task {
                    copy = await files.localCopy(model.entry)
                    fetching = false
                }
            } label: {
                HStack {
                    Label("Send a copy", systemImage: "square.and.arrow.up")
                    if fetching { Spacer(); ProgressView() }
                }
            }
            .disabled(fetching)
            .accessibilityIdentifier("sharing.sendcopy")
        }
    }
}

/// One link's rows: its address to pass on, its role, password, end date,
/// its other options under More options, and Delete.
private struct LinkRows: View {
    let model: SharingModel
    let link: ShareEntry
    /// Its place among the item's links, from 0.
    let index: Int
    /// The password being typed for this link alone.
    @State private var password = ""
    @State private var confirmDelete = false
    /// More options is open.
    @State private var more = false
    /// The password's field has the keyboard.
    @FocusState private var typing: Bool

    /// A row's name for the UI tests: the first link's plain, the others'
    /// with their place ("sharing.link.role.1").
    private func id(_ name: String) -> String { index == 0 ? name : "\(name).\(index)" }

    @ViewBuilder var body: some View {
        if let url = URL(string: link.url), !link.url.isEmpty {
            ShareLink(item: url) {
                // Cut in the middle: the last letters tell links apart.
                Label(link.url, systemImage: "link").lineLimit(1).truncationMode(.middle)
            }
            .accessibilityIdentifier(id("sharing.link"))
        }
        Picker("Access", selection: Binding(get: { link.role }, set: { r in Task { await model.setRole(link, r) } })) {
            ForEach(model.linkRoles, id: \.self) { Text(SharingModel.name($0)).tag($0) }
        }
        .accessibilityIdentifier(id("sharing.link.role"))
        HStack {
            // A link's password is no credential of the person's: they
            // make it up here to pass on with the link, so it is typed
            // in sight (as the Android app has it) in a
            // plain field. As a secure field it made the whole form a
            // sign-in to the system, which then offered the saved
            // Passwords over Add people below.
            TextField(link.hasPassword ? "Password set" : "Password", text: $password)
                .focused($typing)
                .autocorrectionDisabled()
                #if os(iOS)
                .textInputAutocapitalization(.never)
                .keyboardType(.asciiCapable)
                #endif
                .accessibilityIdentifier(id("sharing.password"))
            Button(password.isEmpty && link.hasPassword ? "Remove" : "Set") {
                let p = password
                password = ""
                // The keyboard goes: on a phone it covered Add people.
                typing = false
                Task { await model.setPassword(link, p) }
            }
            .disabled(password.isEmpty && !link.hasPassword)
            .accessibilityIdentifier(id("sharing.password.set"))
        }
        Toggle("End date", isOn: Binding(
            get: { link.expiresMs > 0 },
            set: { on in Task { await model.setExpiry(link, on ? Date().addingTimeInterval(7 * 86_400) : nil) } }))
            .accessibilityIdentifier(id("sharing.expires"))
        if link.expiresMs > 0 {
            DatePicker("Ends", selection: Binding(
                get: { Date(timeIntervalSince1970: Double(link.expiresMs) / 1000) },
                set: { d in Task { await model.setExpiry(link, d) } }),
                in: Date()..., displayedComponents: .date)
                .environment(\.timeZone, SharingModel.endZone)
        }
        // The name on the label alone: on the group it replaced the names
        // of all the rows inside.
        DisclosureGroup(isExpanded: $more) {
            LinkMore(model: model, link: link, id: id)
        } label: {
            Text("More options").accessibilityIdentifier(id("sharing.link.more"))
                #if os(macOS)
                // The Mac opens it by its arrow alone; its words do too.
                .onTapGesture { more.toggle() }
                #endif
        }
        // Asked once, as on the web: whoever has the address loses it, and
        // a new link has another.
        Button("Delete link", role: .destructive) { confirmDelete = true }
            .accessibilityIdentifier(id("sharing.link.delete"))
            .confirmationDialog("Delete this link? It stops working at once.", isPresented: $confirmDelete, titleVisibility: .visible) {
                Button("Delete link", role: .destructive) { Task { await model.stop(link) } }
                    .accessibilityIdentifier("sharing.link.delete.confirm")
            }
    }
}

/// A link's options beyond the everyday ones, as under the web's More:
/// Hide download and a download limit (not on a link that only takes
/// uploads), a label, and its address sent by mail.
private struct LinkMore: View {
    let model: SharingModel
    let link: ShareEntry
    /// A row's name for the UI tests (LinkRows.id).
    let id: (String) -> String
    @State private var limit = ""
    @State private var label = ""
    @State private var to = ""
    @State private var sent = false
    @FocusState private var field: Field?

    private enum Field { case limit, label, to }

    @ViewBuilder var body: some View {
        if link.role != .upload {
            Toggle("Hide download", isOn: Binding(get: { link.hideDownload }, set: { on in Task { await model.setHideDownload(link, on) } }))
                .accessibilityIdentifier(id("sharing.link.hide"))
            LabeledContent("Download limit") {
                TextField("Download limit", text: $limit, prompt: Text("None"))
                    .labelsHidden()
                    .multilineTextAlignment(.trailing)
                    .focused($field, equals: .limit)
                    .onSubmit { field = nil }
                    #if os(iOS)
                    // With a return key, which the number pad has not.
                    .keyboardType(.numbersAndPunctuation)
                    #endif
                    .accessibilityIdentifier(id("sharing.link.limit"))
            }
            // The whole row: at the largest text sizes its name stands over
            // the field, and a tap there did nothing.
            .contentShape(Rectangle())
            .onTapGesture { field = .limit }
            .onAppear { limit = shownLimit }
            .onDisappear { saveLimit() }
        }
        LabeledContent("Label") {
            TextField("Label", text: $label, prompt: Text("None"))
                .labelsHidden()
                .multilineTextAlignment(.trailing)
                .focused($field, equals: .label)
                .onSubmit { field = nil }
                .accessibilityIdentifier(id("sharing.link.label"))
        }
        .contentShape(Rectangle())
        .onTapGesture { field = .label }
        .onAppear { label = link.withName }
        .onDisappear { saveLabel() }
        // Saved as the field is left, as on the web.
        .onChange(of: field) { old, _ in
            if old == .limit { saveLimit() }
            if old == .label { saveLabel() }
        }
        // A link made for one mail address has been sent already.
        if link.kind == "link" { mail }
    }

    /// The limit as the field shows it.
    private var shownLimit: String { link.downloadLimit > 0 ? String(link.downloadLimit) : "" }

    private func saveLimit() { Task { await model.setDownloadLimit(link, limit) } }

    private func saveLabel() { Task { await model.setLabel(link, label) } }

    /// Send link by mail: Hearth sends the address, never the password.
    @ViewBuilder private var mail: some View {
        TextField("Mail address", text: $to)
            .autocorrectionDisabled()
            .focused($field, equals: .to)
            #if os(iOS)
            .textInputAutocapitalization(.never)
            .keyboardType(.emailAddress)
            #endif
            .onChange(of: to) { _, now in if !now.isEmpty { sent = false } }
            .accessibilityIdentifier(id("sharing.link.mailto"))
        Button(sent ? "Mail sent" : "Send link by mail", systemImage: sent ? "checkmark" : "envelope") {
            field = nil
            Task {
                guard await model.mail(link, to: to) else { return }
                sent = true
                to = ""
            }
        }
        .disabled(model.busy || !to.contains("@"))
        .accessibilityIdentifier(id("sharing.link.mail"))
    }
}
