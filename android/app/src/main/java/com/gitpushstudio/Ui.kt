package com.gitpushstudio

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

val Green = Color(0xFF2EA043)
val Red = Color(0xFFDA3633)
val Amber = Color(0xFFD29922)
val Blue = Color(0xFF388BFD)

@Composable
fun AppTheme(dark: Boolean, content: @Composable () -> Unit) {
    val colors = if (dark) darkColorScheme(
        primary = Color(0xFF58A6FF), onPrimary = Color(0xFF04101F), background = Color(0xFF0D1117), surface = Color(0xFF0D1117),
        surfaceVariant = Color(0xFF161B22), surfaceContainer = Color(0xFF161B22), surfaceContainerHigh = Color(0xFF1C2128),
        surfaceContainerLow = Color(0xFF161B22), surfaceContainerHighest = Color(0xFF21262D), secondaryContainer = Color(0xFF1F3A5F),
        onBackground = Color(0xFFE6EDF3), onSurface = Color(0xFFE6EDF3), onSurfaceVariant = Color(0xFF8B949E), outline = Color(0xFF30363D),
    ) else lightColorScheme(
        primary = Color(0xFF0969DA), background = Color(0xFFFFFFFF), surface = Color(0xFFFFFFFF), surfaceVariant = Color(0xFFF6F8FA),
        surfaceContainer = Color(0xFFF6F8FA), secondaryContainer = Color(0xFFDDF4FF), onSurfaceVariant = Color(0xFF59636E), outline = Color(0xFFD0D7DE),
    )
    val base = Typography()
    MaterialTheme(colorScheme = colors, typography = base.copy(
        bodyLarge = base.bodyLarge.copy(fontSize = 14.sp), bodyMedium = base.bodyMedium.copy(fontSize = 13.sp),
        labelLarge = base.labelLarge.copy(fontSize = 13.sp),
    ), content = content)
}

val Mono = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 12.sp, lineHeight = 17.sp)

@Composable
fun Muted(text: String, modifier: Modifier = Modifier, color: Color = MaterialTheme.colorScheme.onSurfaceVariant) =
    Text(text, modifier, color = color, fontSize = 11.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)

/** Compact 34 dp chip-button used everywhere instead of the tall Material button. */
@Composable
fun Btn(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, color: Color? = null, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Box(
        modifier.defaultMinSize(minWidth = 36.dp, minHeight = 34.dp)
            .background((color ?: scheme.surfaceContainerHighest).copy(alpha = if (enabled) 1f else .4f), RoundedCornerShape(8.dp))
            .clickable(enabled = enabled, onClick = onClick).padding(horizontal = 11.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1,
            color = (if (color != null) Color.White else scheme.onSurface).copy(alpha = if (enabled) 1f else .5f))
    }
}

@Composable
fun Chips(modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) =
    Row(modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(vertical = 2.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically, content = content)

@Composable
fun <T> Segments(items: List<T>, selected: T, label: (T) -> String, onSelect: (T) -> Unit) = Chips {
    items.forEach { Btn(label(it), color = if (it == selected) Blue else null) { onSelect(it) } }
}

@Composable
fun Field(value: String, onChange: (String) -> Unit, hint: String, modifier: Modifier = Modifier.fillMaxWidth(), lines: Int = 1, secret: Boolean = false) {
    val scheme = MaterialTheme.colorScheme
    BasicTextField(
        value, onChange, modifier.background(scheme.surfaceVariant, RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 8.dp),
        textStyle = TextStyle(color = scheme.onSurface, fontSize = 14.sp), cursorBrush = SolidColor(scheme.primary),
        singleLine = lines == 1, minLines = lines, maxLines = if (lines == 1) 1 else lines + 4,
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
        decorationBox = { inner -> Box { if (value.isEmpty()) Text(hint, color = scheme.onSurfaceVariant, fontSize = 14.sp); inner() } },
    )
}

@Composable
fun Toggle(label: String, checked: Boolean, onChange: (Boolean) -> Unit) =
    Row(Modifier.clickable { onChange(!checked) }.padding(end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Checkbox(checked, null, Modifier.padding(6.dp))
        Text(label, fontSize = 13.sp)
    }

@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) = Column(
    modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceVariant, RoundedCornerShape(10.dp)).padding(10.dp),
    verticalArrangement = Arrangement.spacedBy(6.dp), content = content,
)

@Composable
fun Menu(label: String, items: List<Pair<String, () -> Unit>>, color: Color? = null) {
    var open by remember { mutableStateOf(false) }
    Box {
        Btn(label, color = color) { open = true }
        DropdownMenu(open, { open = false }) {
            items.forEach { (name, action) -> DropdownMenuItem({ Text(name) }, { open = false; action() }) }
        }
    }
}

/** Asks for one line of text. */
@Composable
fun Prompt(title: String, initial: String = "", onDismiss: () -> Unit, onOk: (String) -> Unit) {
    var text by remember { mutableStateOf(initial) }
    AlertDialog(onDismiss, title = { Text(title, fontSize = 16.sp) }, text = { Field(text, { text = it }, title) },
        confirmButton = { Btn("OK", enabled = text.isNotBlank(), color = Green) { onOk(text.trim()); onDismiss() } },
        dismissButton = { Btn("Cancel", onClick = onDismiss) })
}

@Composable
fun Confirm(title: String, body: String, onDismiss: () -> Unit, onOk: () -> Unit) = AlertDialog(
    onDismiss, title = { Text(title, fontSize = 16.sp) }, text = { Text(body) },
    confirmButton = { Btn("Confirm", color = Red) { onOk(); onDismiss() } }, dismissButton = { Btn("Cancel", onClick = onDismiss) },
)

@Composable
fun DiffText(text: String) {
    if (text.isBlank()) return Muted("No diff. New and unchanged files have none.")
    val lines = remember(text) { text.lineSequence().take(1500).toList() }
    SelectionContainer {
        Column(Modifier.horizontalScroll(rememberScrollState())) {
            lines.forEach {
                val (fg, bg) = when {
                    it.startsWith("@@") -> Blue to Blue.copy(alpha = .1f)
                    it.startsWith("+") -> Green to Green.copy(alpha = .12f)
                    it.startsWith("-") -> Red to Red.copy(alpha = .12f)
                    else -> MaterialTheme.colorScheme.onSurface to Color.Transparent
                }
                Text(it.ifEmpty { " " }, style = Mono, color = fg, modifier = Modifier.background(bg), softWrap = false)
            }
        }
    }
}

@Composable
fun CodeText(text: String) = SelectionContainer {
    Column(Modifier.verticalScroll(rememberScrollState()).horizontalScroll(rememberScrollState())) {
        Text(text.take(100_000), style = Mono, softWrap = false)
    }
}
