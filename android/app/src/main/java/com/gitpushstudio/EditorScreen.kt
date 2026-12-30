package com.gitpushstudio

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.unit.dp

@Composable
fun EditorScreen(vm: AppViewModel) {
    val tab = vm.tabs.getOrNull(vm.tabIndex) ?: return Muted("Open a local or remote file to begin editing.", Modifier.padding(16.dp))
    var value by remember(tab.id) { mutableStateOf(TextFieldValue(tab.content)) }
    if (value.text != tab.content) value = TextFieldValue(tab.content)
    var finding by remember { mutableStateOf(false) }
    var lineNumbers by remember { mutableStateOf(true) }
    var query by remember { mutableStateOf("") }
    var replacement by remember { mutableStateOf("") }
    var closing by remember { mutableStateOf<Int?>(null) }
    val focus = remember { FocusRequester() }
    val clipboard = LocalClipboardManager.current
    closing?.let { i -> Confirm("Discard changes?", vm.tabs.getOrNull(i)?.path.orEmpty(), { closing = null }) { vm.closeTab(i) } }

    fun find(forward: Boolean) {
        if (query.isEmpty()) return
        var at = if (forward) value.text.indexOf(query, value.selection.max, true)
        else value.text.lastIndexOf(query, value.selection.min - 1, true)
        if (at < 0) at = if (forward) value.text.indexOf(query, 0, true) else value.text.lastIndexOf(query, ignoreCase = true)
        if (at >= 0) { value = value.copy(selection = TextRange(at, at + query.length)); focus.requestFocus() }
    }

    Column {
        Chips {
            vm.tabs.forEachIndexed { i, t ->
                Btn((if (t.dirty) "● " else "") + t.path.substringAfterLast('/') + if (t.remote) " ☁" else "", color = if (i == vm.tabIndex) Blue else null) { vm.tabIndex = i }
            }
        }
        Chips {
            Btn("Save", color = Green, enabled = tab.dirty && !vm.busy) { vm.save(false) }
            if (!tab.remote) Btn("Save & push", enabled = !vm.busy) { vm.save(true) }
            Btn("Find") { finding = !finding }
            Btn("#", color = if (lineNumbers) Blue else null) { lineNumbers = !lineNumbers }
            Btn("Reload") { vm.reloadTab() }
            Btn("Copy path") { clipboard.setText(AnnotatedString(tab.path)) }
            Btn("Close") { if (tab.dirty) closing = vm.tabIndex else vm.closeTab(vm.tabIndex) }
        }
        if (finding) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Field(query, { query = it }, "Find", Modifier.weight(1f))
                Muted("${if (query.isEmpty()) 0 else Regex(Regex.escape(query), RegexOption.IGNORE_CASE).findAll(tab.content).count()}")
                Btn("↑") { find(false) }
                Btn("↓") { find(true) }
            }
            Row(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Field(replacement, { replacement = it }, "Replace with", Modifier.weight(1f))
                Btn("All", enabled = query.isNotEmpty()) { vm.setContent(tab.content.replace(query, replacement, true)) }
            }
        }
        // No soft wrapping, so line numbers stay aligned.
        Row(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState())) {
            if (lineNumbers) {
                val count = tab.content.count { it == '\n' } + 1
                Text((1..count).joinToString("\n"), style = Mono.copy(textAlign = TextAlign.End), color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(end = 8.dp))
            }
            Box(Modifier.weight(1f).horizontalScroll(rememberScrollState())) {
                BasicTextField(value, { value = it; if (it.text != tab.content) vm.setContent(it.text) },
                    Modifier.widthIn(min = 320.dp).focusRequester(focus), textStyle = Mono.copy(color = MaterialTheme.colorScheme.onSurface),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false))
            }
        }
    }
}
