package com.gitpushstudio

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels

class MainActivity : ComponentActivity() {
    private val vm: AppViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent { App(vm) }
        if (savedInstanceState == null) handle(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    @Suppress("DEPRECATION")
    private fun handle(intent: Intent) {
        if (intent.action != Intent.ACTION_SEND) return
        val uri = intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)
        // Only content URIs: a file:// URI could point at this app's private files.
        if (uri?.scheme == "content") vm.openUris(listOf(uri))
        else intent.getStringExtra(Intent.EXTRA_TEXT)?.let(vm::paste)
    }

    override fun onResume() {
        super.onResume()
        vm.rescan()
    }

    // Hardware keyboard shortcuts, matching the desktop app.
    override fun onKeyShortcut(keyCode: Int, event: KeyEvent): Boolean {
        if (!event.isCtrlPressed) return super.onKeyShortcut(keyCode, event)
        when (keyCode) {
            KeyEvent.KEYCODE_ENTER -> vm.push(false)
            KeyEvent.KEYCODE_D -> if (event.isShiftPressed) vm.push(true) else return false
            KeyEvent.KEYCODE_K -> vm.paletteOpen = true
            KeyEvent.KEYCODE_R -> vm.rescan()
            KeyEvent.KEYCODE_L -> vm.consoleOpen = !vm.consoleOpen
            KeyEvent.KEYCODE_S -> vm.save(event.isShiftPressed)
            else -> return super.onKeyShortcut(keyCode, event)
        }
        return true
    }
}
