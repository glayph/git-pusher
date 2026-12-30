package com.gitpushstudio

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

@Composable
fun RepoScreen(vm: AppViewModel) = Column {
    Segments(RepoPage.entries.toList(), vm.repoPage, { it.label }) { vm.repoPage = it }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        when (vm.repoPage) {
            RepoPage.Actions -> Actions(vm)
            RepoPage.Branches -> Branches(vm)
            RepoPage.Stashes -> Stashes(vm)
            RepoPage.Settings -> Settings(vm)
            RepoPage.Release -> Release(vm)
            RepoPage.New -> NewRepo(vm)
        }
    }
}

@Composable
private fun Actions(vm: AppViewModel) {
    val browser = LocalUriHandler.current
    val clipboard = LocalClipboardManager.current
    LaunchedEffect(vm.repo) { if (vm.repo != null && vm.runs.isEmpty()) vm.loadRuns() }
    Btn("Refresh", enabled = !vm.busy) { vm.loadRuns() }
    if (vm.runs.isEmpty()) Muted("No workflow runs loaded.")
    vm.runs.forEach { r ->
        Card {
            val state = r.conclusion ?: r.status
            Text(r.name, fontWeight = FontWeight.Bold)
            Muted("● $state  •  ${r.branch}  •  ${r.updated}", color = when (state) { "success" -> Green; "failure" -> Red; else -> Amber })
            Chips {
                Btn("Open") { browser.openUri(r.url) }
                Btn("Copy URL") { clipboard.setText(AnnotatedString(r.url)) }
                Btn("Re-run", enabled = !vm.busy) { vm.rerun(r.id) }
            }
        }
    }
}

@Composable
private fun Branches(vm: AppViewModel) {
    var name by remember { mutableStateOf("") }
    var checkout by remember { mutableStateOf(true) }
    var renaming by remember { mutableStateOf<String?>(null) }
    var deleting by remember { mutableStateOf<Pair<String, Boolean>?>(null) }
    renaming?.let { old -> Prompt("Rename $old to", old, { renaming = null }) { vm.renameBranch(old, it) } }
    deleting?.let { (b, force) -> Confirm(if (force) "Force delete branch" else "Delete branch", b, { deleting = null }) { vm.deleteBranch(b, force) } }
    Field(name, { name = it }, "New branch name")
    Chips {
        Toggle("Checkout", checkout) { checkout = it }
        Btn("Create branch", enabled = name.isNotBlank() && !vm.busy, color = Green) { vm.createBranch(name, checkout); name = "" }
        Btn("Refresh") { vm.rescan() }
    }
    if (vm.branches.isEmpty()) Muted("No local branches. Open or clone a git project.")
    vm.branches.forEach { b ->
        Card {
            Text((if (b.current) "● " else "") + b.name, fontWeight = FontWeight.Bold)
            Muted(b.upstream?.let { "$it  ↑${b.ahead} ↓${b.behind}" } ?: "no upstream")
            Chips {
                if (!b.current) Btn("Switch") { vm.switchBranch(b.name) }
                Btn("Rename") { renaming = b.name }
                if (!b.current) {
                    Btn("Delete") { deleting = b.name to false }
                    Btn("Force delete", color = Red) { deleting = b.name to true }
                }
            }
        }
    }
}

@Composable
private fun Stashes(vm: AppViewModel) {
    var dropping by remember { mutableStateOf<Int?>(null) }
    dropping?.let { i -> Confirm("Drop stash", vm.stashes.getOrNull(i).orEmpty(), { dropping = null }) { vm.dropStash(i) } }
    Btn("Stash changes", color = Green) { vm.stash() }
    if (vm.stashes.isEmpty()) Muted("No stashes.")
    vm.stashes.forEachIndexed { i, s ->
        Card {
            Text(s)
            Chips {
                Btn("Apply") { vm.popStash(i, false) }
                Btn("Pop") { vm.popStash(i, true) }
                Btn("Drop", color = Red) { dropping = i }
            }
        }
    }
}

@Composable
private fun Settings(vm: AppViewModel) {
    LaunchedEffect(vm.repo) { if (vm.repo != null && vm.settings == null) vm.loadSettings() }
    Btn("Reload", enabled = !vm.busy) { vm.loadSettings() }
    val s = vm.settings ?: return Muted("Select a repository to edit its settings.")
    var topics by remember(s.fullName) { mutableStateOf(s.topics.joinToString(", ")) }
    Field(s.description, { vm.settings = s.copy(description = it) }, "Description", lines = 2)
    Field(s.homepage, { vm.settings = s.copy(homepage = it) }, "Homepage")
    Field(topics, { topics = it }, "Topics (comma separated)")
    Field(s.defaultBranch, { vm.settings = s.copy(defaultBranch = it) }, "Default branch")
    Chips {
        Toggle("Private", s.private) { vm.settings = s.copy(private = it) }
        Toggle("Issues", s.issues) { vm.settings = s.copy(issues = it) }
        Toggle("Wiki", s.wiki) { vm.settings = s.copy(wiki = it) }
        Toggle("Projects", s.projects) { vm.settings = s.copy(projects = it) }
    }
    Btn("Save to GitHub", enabled = !vm.busy, color = Green) {
        vm.saveSettings(s.copy(topics = topics.split(',', ' ').map { it.trim().lowercase() }.filter { it.isNotEmpty() }.distinct()))
    }
}

@Composable
private fun Release(vm: AppViewModel) {
    var title by remember { mutableStateOf("") }
    var base by remember(vm.repo) { mutableStateOf(vm.repo?.defaultBranch ?: "main") }
    var body by remember { mutableStateOf("") }
    var tag by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    var notes by remember { mutableStateOf("") }
    Card {
        Text("Pull request", fontWeight = FontWeight.Bold)
        Muted("Head branch: ${vm.branch}")
        Field(base, { base = it }, "Base branch")
        Field(title, { title = it }, "Title")
        if (vm.message.isNotBlank()) Btn("Use commit message") { title = vm.message }
        Field(body, { body = it }, "Body", lines = 3)
        Btn("Create pull request", enabled = !vm.busy && vm.repo != null && title.isNotBlank() && base != vm.branch, color = Green) { vm.createPr(title, base, body) }
    }
    Card {
        Text("Release", fontWeight = FontWeight.Bold)
        Field(tag, { tag = it }, "Tag, e.g. v0.1.0")
        Field(name, { name = it }, "Name")
        Field(notes, { notes = it }, "Notes", lines = 3)
        Btn("Publish release", enabled = !vm.busy && vm.repo != null && tag.isNotBlank(), color = Green) { vm.createRelease(tag, name.ifBlank { tag }, notes) }
    }
}

@Composable
private fun NewRepo(vm: AppViewModel) {
    var name by remember { mutableStateOf("") }
    var desc by remember { mutableStateOf("") }
    var private by remember { mutableStateOf(true) }
    Field(name, { name = it }, "Repository name")
    Field(desc, { desc = it }, "Description (optional)")
    Toggle("Private repository", private) { private = it }
    Btn("Create repository", enabled = !vm.busy && name.isNotBlank(), color = Green) { vm.createRepo(name, desc, private) }
}
