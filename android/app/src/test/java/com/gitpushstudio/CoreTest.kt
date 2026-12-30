package com.gitpushstudio

import org.eclipse.jgit.api.Git
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class CoreTest {
    @get:Rule val tmp = TemporaryFolder()
    private val log: Log = { _, _ -> }
    private val me = Identity("Tester", "t@example.com")

    private fun bare(): File = tmp.newFolder().also { Git.init().setBare(true).setDirectory(it).call().close() }
    private fun project(vararg files: Pair<String, String>): File = tmp.newFolder().also { d ->
        files.forEach { (n, c) -> File(d, n).apply { parentFile!!.mkdirs(); writeText(c) } }
    }
    private fun push(dir: File, remote: File, files: List<String>, mode: PushMode = PushMode.Direct, amend: Boolean = false, msg: String = "feat: x") =
        GitEngine.executePush(PushRequest(dir, "origin", remote.toURI().toString(), "main", mode, msg, "", amend, false, me, files, null, "t"), log)

    @Test fun pushThenUpdateFromPlainFolder() {
        val remote = bare()
        push(project("a.txt" to "one\n", "dir/b.txt" to "two\n"), remote, listOf("a.txt", "dir/b.txt"))
        // A second plain upload builds on remote history and keeps files it does not contain.
        val second = project("a.txt" to "changed\n")
        push(second, remote, listOf("a.txt"))
        assertEquals(2, GitEngine.commits(second).size)
        val clone = tmp.newFolder()
        GitEngine.clone(remote.toURI().toString(), "main", clone, "t", log)
        assertEquals("changed\n", File(clone, "a.txt").readText())
        assertTrue(File(clone, "dir/b.txt").exists())
    }

    @Test fun amendNeedsForceAndLeaseWorks() {
        val remote = bare()
        val dir = project("a.txt" to "one\n")
        push(dir, remote, listOf("a.txt"))
        File(dir, "a.txt").writeText("two\n")
        assertThrows(Exception::class.java) { push(dir, remote, listOf("a.txt"), amend = true) }
        push(dir, remote, listOf("a.txt"), PushMode.Lease)
    }

    @Test fun patchApplyReverseAndCheck() {
        val dir = project("a.txt" to "1\n2\n3\n")
        push(dir, bare(), listOf("a.txt"))
        File(dir, "a.txt").writeText("1\ntwo\n3\n")
        val diff = GitEngine.diff(dir, "a.txt")
        val patch = Patches.parse("x.patch", diff)
        assertEquals("M", patch.files.single().badge)
        val applied = Patches.apply(patch.files, ApplyOptions(), { "1\n2\n3\n" })
        assertEquals("1\ntwo\n3\n", applied.single().content)
        val back = Patches.apply(patch.files, ApplyOptions(reverse = true), { "1\ntwo\n3\n" })
        assertEquals("1\n2\n3\n", back.single().content)
        assertThrows(PatchException::class.java) { Patches.apply(patch.files, ApplyOptions(), { "nope\n" }) }
    }

    @Test fun formatPatchRoundTripWithAm() {
        val remote = bare()
        val dir = project("a.txt" to "1\n")
        push(dir, remote, listOf("a.txt"))
        File(dir, "a.txt").writeText("1\n2\n")
        File(dir, "new.txt").writeText("n\n")
        push(dir, remote, listOf("a.txt", "new.txt"), msg = "feat: second")
        val patch = Patches.parse("p.patch", GitEngine.formatPatch(dir, "HEAD").toByteArray().toString(Charsets.ISO_8859_1))
        assertTrue(patch.isMbox)
        assertEquals("feat: second", patch.subject)
        Git.open(dir).use { it.reset().setMode(org.eclipse.jgit.api.ResetCommand.ResetType.HARD).setRef("HEAD~1").call() }
        GitEngine.executePatch(PatchRequest(listOf(patch), false, dir, tmp.newFolder(), "origin", remote.toURI().toString(), "main", "main",
            PushMode.Force, true, ApplyOptions(), "", "", false, false, true, me, null, "t"), log)
        assertEquals("1\n2\n", File(dir, "a.txt").readText())
        assertEquals("feat: second", GitEngine.commits(dir).first().subject)
    }

    @Test fun scannerAndTerminal() {
        val dir = project("a.txt" to "x\n", ".env" to "K=1", "node_modules/m.js" to "")
        val files = Scanner.scan(dir, DEFAULT_IGNORE, emptyMap(), true).associateBy { it.path }
        assertTrue(files.getValue("a.txt").selected)
        assertFalse(files.getValue("node_modules/m.js").selected)
        assertFalse(files.getValue(".env").selected)
        assertThrows(IllegalArgumentException::class.java) { Scanner.safe(dir, "../x") }
        assertEquals(listOf("commit", "-m", "a b"), Terminal.split("commit -m \"a b\""))
        Terminal.run(dir, "init", "", me, log)
        Terminal.run(dir, "add a.txt", "", me, log)
        Terminal.run(dir, "commit -m first", "", me, log)
        assertTrue(Terminal.run(dir, "log --oneline", "", me, log).contains("first"))
        assertEquals("fix: x", Scanner.applyPrefix("feat: x", "fix"))
    }
}
