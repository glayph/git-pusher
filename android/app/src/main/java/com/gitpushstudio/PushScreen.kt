package com.gitpushstudio

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

@Composable
fun PushScreen(vm: AppViewModel) {
    var confirmForce by remember { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    if (confirmForce) Confirm("Force push", "${vm.mode.label} can overwrite history on ${vm.branch}.", { confirmForce = false }) { vm.push(false) }
    if (saving) {
        val ignore = vm.cfg.profiles.getOrNull(vm.cfg.profile)?.ignore ?: DEFAULT_IGNORE
        Prompt("Ignore patterns (comma separated)", ignore.joinToString(", "), { saving = false }) { v ->
            vm.saveProfile(v.split(',').map { it.trim() }.filter { it.isNotEmpty() })
        }
    }
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Chips {
                Btn("Files", color = if (!vm.patchMode) Blue else null) { vm.patchMode = false }
                Btn("Patch (${vm.patches.size})", color = if (vm.patchMode) Blue else null) { vm.patchMode = true }
                Menu("Profile: ${vm.cfg.profiles.getOrNull(vm.cfg.profile)?.name ?: "-"} ▾", vm.cfg.profiles.mapIndexed { i, p -> p.name to { vm.applyProfile(i) } })
                Btn("Save profile") { saving = true }
            }
            if (vm.patchMode) PatchPanel(vm)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Field(vm.remote, { vm.remote = it }, "Remote", Modifier.weight(1f))
                Field(vm.branch, { vm.branch = it }, "Branch", Modifier.weight(2f))
                if (vm.remoteBranches.isNotEmpty()) Menu("▾", vm.remoteBranches.map { b -> b to { vm.branch = b } })
            }
            Segments(PushMode.entries.toList(), vm.mode, { it.label }) { vm.mode = it }
            if (vm.mode == PushMode.BranchPr) Btn("Auto branch name") { vm.branch = "gitpush/${System.currentTimeMillis() / 1000}" }
            Chips {
                listOf("feat", "fix", "chore", "refactor", "docs").forEach { p -> Btn(p) { vm.message = Scanner.applyPrefix(vm.message, p) } }
                Btn("✨ Suggest", color = Blue) {
                    vm.message = if (vm.patchMode && vm.patches.isNotEmpty()) vm.patches[vm.patchIndex.coerceIn(vm.patches.indices)].suggestedMessage()
                    else Scanner.suggestMessage(vm.files)
                }
            }
            Field(vm.message, { vm.message = it }, "Commit message")
            Field(vm.description, { vm.description = it }, "Description (optional)", lines = 2)
            Field(vm.tag, { vm.tag = it }, "Tag (optional), e.g. v1.0.0")
            Toggle("Amend last commit (needs force)", vm.amend) { vm.amend = it }
            Muted("Local sync")
            Chips {
                Btn("Fetch") { vm.fetch() }
                Btn("Pull") { vm.pull() }
                Btn("Stash") { vm.stash() }
                Btn("Pop stash") { vm.popStash() }
            }
        }
        // Action bar stays pinned above the keyboard and navigation.
        val missing = vm.missing()
        val ready = missing.isEmpty() && !vm.busy
        Muted(if (missing.isEmpty()) "✓ Ready: ${if (vm.patchMode) "${vm.patches.size} patch(es)" else "${vm.files.count { it.selected }} file(s)"} → ${vm.branch}"
        else "Missing: ${missing.joinToString()}", color = if (missing.isEmpty()) Green else Amber)
        Row(Modifier.padding(vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Btn(if (vm.patchMode) "Check" else "Dry run", enabled = !vm.busy) { vm.push(true) }
            if (vm.patchMode) Btn("Local only", enabled = !vm.busy && vm.patches.isNotEmpty()) { vm.push(false, localOnly = true) }
            Btn(if (vm.patchMode) "Push patch" else "Commit & push", Modifier.weight(1f), ready, Green) {
                if (vm.mode == PushMode.Force || vm.mode == PushMode.Lease) confirmForce = true else vm.push(false)
            }
        }
    }
}

@Composable
private fun PatchPanel(vm: AppViewModel) {
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { vm.openUris(it) }
    val clipboard = LocalClipboardManager.current
    Chips {
        Btn("Open .patch / .diff", color = Blue) { pick.launch(arrayOf("*/*")) }
        Btn("Paste") { vm.paste(clipboard.getText()?.text.orEmpty()) }
        if (vm.patches.isNotEmpty()) Btn("Clear") { vm.clearPatches() }
    }
    val i = vm.patchIndex.coerceAtMost(vm.patches.size - 1)
    val patch = vm.patches.getOrNull(i) ?: return
    var showHunks by remember(patch) { mutableStateOf(false) }
    if (vm.patches.size > 1) Chips {
        vm.patches.forEachIndexed { n, p -> Btn("${n + 1}. ${p.name}", color = if (n == i) Blue else null) { vm.patchIndex = n } }
    }
    Card {
        Text(patch.subject?.let(::utf8) ?: patch.name, fontWeight = FontWeight.Bold)
        patch.author?.let { Muted(utf8(it)) }
        patch.secret?.let { Muted("⚠ $it", color = Red) }
        Muted("${patch.files.size} files  •  +${patch.files.sumOf { it.additions }} −${patch.files.sumOf { it.deletions }}  •  ${size(patch.raw.length.toLong())}")
        patch.files.take(50).forEach { Muted("${it.badge}  ${utf8(it.path.substringAfter('/'))}  +${it.additions} −${it.deletions}") }
        Chips {
            Btn(if (showHunks) "Hide diff" else "View diff") { showHunks = !showHunks }
            Btn("Copy") { clipboard.setText(AnnotatedString(utf8(patch.raw))) }
            Btn("↑", enabled = i > 0) { vm.movePatch(i, -1) }
            Btn("↓", enabled = i < vm.patches.lastIndex) { vm.movePatch(i, 1) }
            Btn("Remove", color = Red) { vm.removePatch(i) }
        }
        if (showHunks) DiffText(utf8(patch.raw))
    }
    Card {
        Text("Patch options", fontWeight = FontWeight.Bold)
        Segments(listOf(true, false), vm.remoteClone, { if (it) "Remote repo (temp clone)" else "Loaded local project" }) { vm.remoteClone = it }
        Segments(listOf(false, true), vm.useAm, { if (it) "am (keep commits)" else "apply + commit" }) { vm.useAm = it }
        Chips {
            Muted("Strip")
            (0..3).forEach { n -> Btn("-p$n", color = if (vm.options.strip == n) Blue else null) { vm.options = vm.options.copy(strip = n) } }
        }
        Chips {
            Toggle("3-way", vm.options.threeWay) { vm.options = vm.options.copy(threeWay = it) }
            Toggle("Ignore whitespace", vm.options.ignoreWs) { vm.options = vm.options.copy(ignoreWs = it) }
            Toggle("Reverse (-R)", vm.options.reverse) { vm.options = vm.options.copy(reverse = it) }
        }
    }
}
