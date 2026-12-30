package com.gitpushstudio

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

@Composable
fun HistoryScreen(vm: AppViewModel) {
    var pending by remember { mutableStateOf("") }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/x-patch")) { uri -> uri?.let { vm.writeText(it, pending) } }
    fun export(name: String, text: String) { pending = text; save.launch(name) }
    var confirm by remember { mutableStateOf<Pair<String, () -> Unit>?>(null) }
    confirm?.let { (title, run) -> Confirm(title, "This creates a new commit on ${vm.branch}.", { confirm = null }, run) }
    val detail = vm.detail
    if (detail == null) {
        Column {
            Chips {
                Btn("Reload") { vm.rescan() }
                Btn("Export diff as .patch") { vm.fullDiff { export("${vm.projectDir?.name}.patch", it) } }
            }
            if (vm.commits.isEmpty()) Muted("No commits. Open or clone a git project.", Modifier.padding(16.dp))
            LazyColumn(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                items(vm.commits, key = { it.sha }) { c ->
                    Card(Modifier.clickable { vm.showCommit(c.sha) }) {
                        Text(c.subject)
                        Muted("${c.short}  •  ${c.author}  •  ${c.date}")
                    }
                }
            }
        }
        return
    }
    BackHandler { vm.detail = null }
    val clipboard = LocalClipboardManager.current
    val commit = vm.commits.firstOrNull { it.sha == detail.sha }
    Column {
        Chips {
            Btn("←") { vm.detail = null }
            Btn("Export .patch", color = Blue) { vm.commitPatch(detail.sha) { export("${detail.sha.take(7)}.patch", it) } }
            Btn("Load in Patch") { vm.loadCommitAsPatch(detail.sha) }
            Btn("Copy SHA") { clipboard.setText(AnnotatedString(detail.sha)) }
            Btn("Cherry-pick") { confirm = "Cherry-pick ${detail.sha.take(7)}?" to { vm.cherryPick(detail.sha) } }
            Btn("Revert", color = Red) { confirm = "Revert ${detail.sha.take(7)}?" to { vm.revert(detail.sha) } }
        }
        LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            item {
                Card {
                    Text(detail.body, fontWeight = FontWeight.Bold)
                    commit?.let { Muted("${it.author} <${it.email}>  •  ${it.date}") }
                    detail.files.forEach { (s, p) -> Muted("$s  $p") }
                }
            }
            item { DiffText(detail.diff) }
        }
    }
}
