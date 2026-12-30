package com.gitpushstudio

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun App(vm: AppViewModel) = AppTheme(vm.cfg.dark) {
    Surface(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().systemBarsPadding().imePadding()) {
            TopBar(vm)
            if (vm.busy) LinearProgressIndicator(Modifier.fillMaxWidth().height(2.dp)) else Spacer(Modifier.height(2.dp))
            Box(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 8.dp)) {
                when (vm.tab) {
                    Tab.Files -> FilesScreen(vm)
                    Tab.Editor -> EditorScreen(vm)
                    Tab.Push -> PushScreen(vm)
                    Tab.History -> HistoryScreen(vm)
                    Tab.Repo -> RepoScreen(vm)
                }
            }
            StatusLine(vm)
            BottomBar(vm)
        }
        if (vm.consoleOpen) ModalBottomSheet({ vm.consoleOpen = false }, sheetState = rememberModalBottomSheetState(true)) { Console(vm) }
        if (vm.settingsOpen) ModalBottomSheet({ vm.settingsOpen = false }, sheetState = rememberModalBottomSheetState(true)) { SettingsSheet(vm) }
        if (vm.paletteOpen) Palette(vm)
    }
}

@Composable
private fun TopBar(vm: AppViewModel) {
    var picking by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().padding(start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).clickable { picking = true }.padding(vertical = 4.dp)) {
            Text(vm.repo?.fullName ?: "Select repository ▾", fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Muted("⎇ ${vm.branch}  •  ${vm.projectDir?.name ?: "no project"}")
        }
        IconButton({ vm.paletteOpen = true }) { Icon(Icons.Default.Search, "Command palette") }
        IconButton({ vm.update(vm.cfg.copy(dark = !vm.cfg.dark)) }) { Text(if (vm.cfg.dark) "☀" else "☾", fontSize = 18.sp) }
        IconButton({ vm.settingsOpen = true }) { Icon(Icons.Default.Settings, "Settings") }
    }
    if (picking) RepoPicker(vm) { picking = false }
}

@Composable
private fun RepoPicker(vm: AppViewModel, close: () -> Unit) {
    var query by remember { mutableStateOf("") }
    val recent = vm.cfg.recentRepos
    val list = vm.repos.filter { it.fullName.contains(query, true) }.sortedBy { val i = recent.indexOf(it.fullName); if (i < 0) 99 else i }
    AlertDialog(close, confirmButton = { Btn("Close", onClick = close) }, dismissButton = { Btn("Refresh") { vm.refreshRepos() } },
        title = { Field(query, { query = it }, "Filter repositories") },
        text = {
            if (list.isEmpty()) Muted(if (vm.token == null) "Add a GitHub account in Settings." else "No matching repositories.")
            LazyColumn(Modifier.heightIn(max = 420.dp)) {
                items(list, key = { it.fullName }) { r ->
                    Column(Modifier.fillMaxWidth().clickable { vm.selectRepo(r); close() }.padding(vertical = 8.dp)) {
                        Text((if (r.private) "🔒 " else "") + r.fullName)
                        if (r.description.isNotEmpty()) Muted(r.description)
                    }
                }
            }
        })
}

@Composable
private fun StatusLine(vm: AppViewModel) {
    val last = vm.logs.lastOrNull()
    Row(Modifier.fillMaxWidth().clickable { vm.consoleOpen = true }.padding(horizontal = 10.dp, vertical = 5.dp)) {
        Muted("⌃ " + (last?.message?.lineSequence()?.firstOrNull() ?: "Log & terminal"), color = logColor(last?.level ?: LogLevel.Info))
    }
}

@Composable
private fun BottomBar(vm: AppViewModel) {
    HorizontalDivider()
    Row(Modifier.fillMaxWidth()) {
        Tab.entries.forEach { t ->
            val icon = when (t) {
                Tab.Files -> Icons.Default.Menu; Tab.Editor -> Icons.Default.Edit; Tab.Push -> Icons.Default.Send
                Tab.History -> Icons.Default.DateRange; Tab.Repo -> Icons.Default.Build
            }
            val color = if (vm.tab == t) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
            Column(Modifier.weight(1f).clickable { vm.tab = t }.padding(vertical = 5.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Icon(icon, null, Modifier.size(20.dp), tint = color)
                Text(t.label, fontSize = 10.sp, color = color)
            }
        }
    }
}

@Composable
fun logColor(level: LogLevel) = when (level) {
    LogLevel.Success -> Green; LogLevel.Warning -> Amber; LogLevel.Error -> Red; LogLevel.Command -> Blue
    LogLevel.Info -> MaterialTheme.colorScheme.onSurfaceVariant
}

/** Log drawer with the git terminal. */
@Composable
private fun Console(vm: AppViewModel) {
    var command by remember { mutableStateOf("") }
    var historyIndex by remember { mutableIntStateOf(-1) }
    val clipboard = LocalClipboardManager.current
    val browser = LocalUriHandler.current
    Column(Modifier.fillMaxWidth().fillMaxHeight(.8f).padding(horizontal = 10.dp).imePadding()) {
        Chips {
            Btn("Copy log") { clipboard.setText(AnnotatedString(vm.logs.joinToString("\n") { it.message })) }
            Btn("Clear") { vm.clearLog() }
            vm.lastUrl?.let { url -> Btn("Open last URL") { browser.openUri(url) }; Btn("Copy URL") { clipboard.setText(AnnotatedString(url)) } }
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), reverseLayout = true) {
            items(vm.logs.asReversed()) { Text(it.message, style = Mono, color = logColor(it.level)) }
        }
        Chips {
            Terminal.QUICK.forEach { Btn(it, enabled = !vm.busy) { vm.terminal(it) } }
            Btn("help") { vm.log(LogLevel.Info, Terminal.HELP) }
        }
        Row(Modifier.padding(bottom = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("$ git", style = Mono, color = Green)
            Field(command, { command = it }, "status, log, commit -m \"…\"", Modifier.weight(1f))
            Btn("↑", enabled = vm.cfg.history.isNotEmpty()) {
                historyIndex = (historyIndex + 1) % vm.cfg.history.size
                command = vm.cfg.history[historyIndex]
            }
            Btn("Run", enabled = !vm.busy && command.isNotBlank(), color = Green) { vm.terminal(command); command = ""; historyIndex = -1 }
        }
    }
}

@Composable
private fun SettingsSheet(vm: AppViewModel) {
    var token by remember { mutableStateOf("") }
    val c = vm.cfg
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(12.dp).imePadding(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Accounts", fontWeight = FontWeight.Bold)
        c.accounts.forEach { a ->
            Card {
                Text("@${a.username}" + if (c.active == a.id) "  ✓ active" else "")
                Muted(a.scopes)
                Chips {
                    if (c.active != a.id) Btn("Switch") { vm.switchAccount(a.id) } else Btn("Disconnect") { vm.disconnect() }
                    Btn("Remove", color = Red) { vm.removeAccount(a.id) }
                }
            }
        }
        Field(token, { token = it }, "GitHub personal access token", secret = true)
        Btn("Add / Connect", enabled = token.isNotBlank() && !vm.busy, color = Green) { vm.addAccount(token); token = "" }
        Muted("Encrypted with the Android Keystore. Needs repo access; add workflow scope to push workflow files.")
        Text("Commits", fontWeight = FontWeight.Bold)
        Field(c.authorName, { vm.update(c.copy(authorName = it)) }, "Author name (optional)")
        Field(c.authorEmail, { vm.update(c.copy(authorEmail = it)) }, "Author email (optional)")
        Field(c.defaultBranch, { vm.update(c.copy(defaultBranch = it)) }, "Default branch")
        Toggle("Remove single top folder in ZIP", c.flattenZip) { vm.update(c.copy(flattenZip = it)) }
        Toggle("Scan files & patches for secrets", c.scanSecrets) { vm.update(c.copy(scanSecrets = it)); vm.rescan() }
        Spacer(Modifier.height(24.dp))
    }
}

@Composable
private fun Palette(vm: AppViewModel) {
    var query by remember { mutableStateOf("") }
    fun go(tab: Tab, page: RepoPage? = null) { vm.tab = tab; page?.let { vm.repoPage = it } }
    val commands: List<Pair<String, () -> Unit>> = listOf(
        "Push now" to { vm.push(false) }, "Dry run" to { vm.push(true) }, "Fetch" to { vm.fetch() }, "Pull rebase" to { vm.pull() },
        "Stash" to { vm.stash() }, "Pop stash" to { vm.popStash() }, "Rescan" to { vm.rescan() }, "Clone selected repository" to { vm.cloneSelected() },
        "Open files" to { go(Tab.Files) }, "Open editor" to { go(Tab.Editor) }, "Open patch" to { vm.patchMode = true; go(Tab.Push) },
        "Open diff / history" to { go(Tab.History) }, "Open repo control" to { go(Tab.Repo) }, "Branches" to { go(Tab.Repo, RepoPage.Branches) },
        "Workflow runs" to { go(Tab.Repo, RepoPage.Actions) }, "PR & Release" to { go(Tab.Repo, RepoPage.Release) },
        "New repository" to { go(Tab.Repo, RepoPage.New) }, "Settings" to { vm.settingsOpen = true },
        "Toggle log" to { vm.consoleOpen = true }, "Toggle theme" to { vm.update(vm.cfg.copy(dark = !vm.cfg.dark)) },
    )
    fun matches(name: String): Boolean {
        var i = 0
        for (ch in name.lowercase()) if (i < query.length && ch == query[i].lowercaseChar()) i++
        return i == query.length
    }
    AlertDialog({ vm.paletteOpen = false }, confirmButton = {}, title = { Field(query, { query = it }, "Type a command…") },
        text = {
            LazyColumn(Modifier.heightIn(max = 380.dp)) {
                items(commands.filter { matches(it.first) }) { (name, run) ->
                    Text(name, Modifier.fillMaxWidth().clickable { vm.paletteOpen = false; run() }.padding(vertical = 10.dp))
                }
            }
        })
}
