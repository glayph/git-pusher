package com.gitpushstudio

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.io.File

fun size(b: Long) = when { b >= 1 shl 20 -> "%.1f MB".format(b / 1048576.0); b >= 1024 -> "%.1f KB".format(b / 1024.0); else -> "$b B" }

@Composable
fun statusColor(s: FileStatus) = when (s) {
    FileStatus.Added, FileStatus.Untracked -> Green; FileStatus.Modified -> Amber; FileStatus.Deleted -> Red
    else -> MaterialTheme.colorScheme.onSurfaceVariant
}

@Composable
fun FilesScreen(vm: AppViewModel) {
    var remoteView by remember { mutableStateOf(false) }
    val folder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { it?.let(vm::openFolder) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { vm.openUris(it) }
    val zip = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/zip")) { it?.let(vm::exportZip) }
    var prompt by remember { mutableStateOf<Pair<String, (String) -> Unit>?>(null) }
    prompt?.let { (title, ok) -> Prompt(title, onDismiss = { prompt = null }, onOk = ok) }
    val viewing = vm.viewing
    if (viewing != null && !remoteView) return FileView(vm, viewing)

    Column {
        Chips {
            Menu("Open ▾", listOf<Pair<String, () -> Unit>>(
                "Folder" to { folder.launch(null) },
                "Files / ZIP / patch" to { pick.launch(arrayOf("*/*")) },
                "Clone selected repo" to { vm.cloneSelected() },
            ), color = Blue)
            if (vm.cfg.recentProjects.isNotEmpty()) Menu("Recent ▾", vm.cfg.recentProjects.map { p -> File(p).name to { vm.open(File(p)) } })
            Btn("Local", color = if (!remoteView) Blue else null) { remoteView = false }
            Btn("Remote", color = if (remoteView) Blue else null) { remoteView = true; if (vm.remoteTree.isEmpty()) vm.loadTree() }
            if (!remoteView && vm.projectDir != null) Menu("⋯", listOf<Pair<String, () -> Unit>>(
                "New file" to { prompt = "New file path" to vm::createFile },
                "New folder" to { prompt = "New folder path" to vm::createFolder },
                "Rescan" to { vm.rescan() },
                "Export as ZIP" to { zip.launch("${vm.projectDir?.name}.zip") },
                ".gitignore: general" to { vm.gitignoreTemplate("general") },
                ".gitignore: Rust" to { vm.gitignoreTemplate("rust") },
                ".gitignore: Node" to { vm.gitignoreTemplate("node") },
                ".gitignore: Python" to { vm.gitignoreTemplate("python") },
                "Delete app copy of project" to { vm.projectDir?.let { vm.deleteProject(it.absolutePath) } },
            ))
        }
        if (remoteView) RemoteTree(vm) else LocalList(vm)
    }
}

@Composable
private fun LocalList(vm: AppViewModel) {
    if (vm.projectDir == null) return Muted("Open a folder, ZIP or files, or clone the selected repository.", Modifier.padding(16.dp))
    val shown = vm.files.filter {
        it.path.contains(vm.search, true) && when (vm.filter) {
            FileFilter.All -> true; FileFilter.Changed -> it.status != FileStatus.Unchanged && it.status != FileStatus.Ignored
            FileFilter.Selected -> it.selected; FileFilter.Warnings -> it.secret != null || it.large
        }
    }
    Field(vm.search, { vm.search = it }, "Search ${vm.files.size} files")
    Segments(FileFilter.entries.toList(), vm.filter, { f ->
        if (f == FileFilter.Warnings) "Warn (${vm.files.count { it.secret != null || it.large }})" else f.label
    }) { vm.filter = it }
    Chips {
        Muted("${vm.files.count { it.selected }} selected")
        Btn("All") { vm.select("all") }
        Btn("Changed") { vm.select("changed") }
        Btn("None") { vm.select("none") }
    }
    LazyColumn(Modifier.fillMaxSize()) {
        items(shown, key = { it.path }) { f ->
            Row(Modifier.fillMaxWidth().clickable { vm.show(f.path) }, verticalAlignment = Alignment.CenterVertically) {
                Checkbox(f.selected, { vm.toggle(f.path) }, enabled = !f.large, modifier = Modifier.size(36.dp))
                Column(Modifier.weight(1f).padding(vertical = 3.dp)) {
                    Text(f.path.substringAfterLast('/'), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val warn = f.secret ?: if (f.large) "Exceeds GitHub 100 MB limit" else null
                    Muted(warn?.let { "⚠ $it" } ?: "${f.path.substringBeforeLast('/', "./")}  •  ${size(f.size)}", color = if (warn != null) Red else MaterialTheme.colorScheme.onSurfaceVariant)
                }
                Text(f.status.badge, color = statusColor(f.status), fontWeight = FontWeight.Bold, modifier = Modifier.padding(horizontal = 6.dp))
            }
        }
    }
}

@Composable
private fun FileView(vm: AppViewModel, path: String) {
    var showDiff by remember(path) { mutableStateOf(false) }
    var renaming by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    val clipboard = LocalClipboardManager.current
    BackHandler { vm.show(null) }
    if (renaming) Prompt("Rename / move to", path, { renaming = false }) { vm.rename(path, it); vm.show(null) }
    if (deleting) Confirm("Delete file", path, { deleting = false }) { vm.delete(path); vm.show(null) }
    Column {
        Chips {
            Btn("←") { vm.show(null) }
            Btn("Preview", color = if (!showDiff) Blue else null) { showDiff = false }
            Btn("Diff", color = if (showDiff) Blue else null) { showDiff = true }
            Btn("Edit", color = Green) { vm.edit(path) }
            Menu("⋯", listOf<Pair<String, () -> Unit>>(
                "Copy content" to { clipboard.setText(AnnotatedString(if (showDiff) vm.diff else vm.preview)) },
                "Copy path" to { clipboard.setText(AnnotatedString(path)) },
                "Rename / move" to { renaming = true },
                "Duplicate" to { vm.duplicate(path) },
                "Add to .gitignore" to { vm.addIgnore(path) },
                "Delete" to { deleting = true },
            ))
        }
        Muted(path)
        if (showDiff) LazyColumn { item { DiffText(vm.diff) } } else CodeText(vm.preview)
    }
}

@Composable
private fun RemoteTree(vm: AppViewModel) {
    var query by remember { mutableStateOf("") }
    var open by remember(vm.repo) { mutableStateOf(setOf<String>()) }
    var creating by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf<TreeEntry?>(null) }
    val clipboard = LocalClipboardManager.current
    if (creating) Prompt("New remote file path", onDismiss = { creating = false }) { vm.createRemoteFile(it) }
    deleting?.let { e -> Confirm("Delete from GitHub", "This commits a deletion of ${e.path}.", { deleting = null }) { vm.deleteRemoteFile(e) } }
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Field(query, { query = it }, "Filter remote files", Modifier.weight(1f))
        Btn("Reload") { vm.loadTree() }
        Btn("+") { creating = true }
    }
    val shown = vm.remoteTree.filter { e ->
        if (query.isNotEmpty()) !e.dir && e.path.contains(query, true)
        else generateSequence(e.path.substringBeforeLast('/', "").ifEmpty { null }) { it.substringBeforeLast('/', "").ifEmpty { null } }.all { it in open }
    }.sortedWith(compareBy { it.path.split('/').let { p -> p.mapIndexed { i, s -> (if (i < p.lastIndex || it.dir) "0" else "1") + s }.joinToString("\u0001") } })
    LazyColumn(Modifier.fillMaxSize()) {
        items(shown, key = { it.path }) { e ->
            val depth = if (query.isEmpty()) e.path.count { it == '/' } else 0
            Row(Modifier.fillMaxWidth().clickable {
                if (e.dir) open = if (e.path in open) open - e.path else open + e.path else vm.editRemote(e.path)
            }.padding(start = (depth * 14).dp), verticalAlignment = Alignment.CenterVertically) {
                Text((if (!e.dir) "   " else if (e.path in open) "▾ " else "▸ ") + if (query.isEmpty()) e.path.substringAfterLast('/') else e.path,
                    Modifier.weight(1f).padding(vertical = 8.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (!e.dir) Menu("⋯", listOf<Pair<String, () -> Unit>>(
                    "Open in editor" to { vm.editRemote(e.path) },
                    "Copy path" to { clipboard.setText(AnnotatedString(e.path)) },
                    "Delete" to { deleting = e },
                ))
            }
        }
    }
}
