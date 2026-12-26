package io.github.bstrauss.newspeak.devtool

import com.intellij.openapi.Disposable
import com.intellij.openapi.util.Disposer
import com.intellij.openapi.util.io.NioFiles
import com.intellij.openapi.vfs.newvfs.impl.VfsRootAccess
import java.nio.file.Files
import java.nio.file.Path

/**
 * Lets a light test's virtual file system reach the temporary directory by
 * its real path as well as its own: where the directory is reached through
 * a link -- macOS' `/var/folders`, which is `/private/var/folders` -- the
 * platform resolves the link, and the real path lies outside the roots a
 * light test may reach. Until [disposable] is disposed.
 */
fun allowTheTemporaryDirectory(disposable: Disposable) {
    val temporary = Path.of(System.getProperty("java.io.tmpdir"))
    VfsRootAccess.allowRootAccess(disposable, temporary.toString(), temporary.toRealPath().toString())
}

/**
 * A directory of a test's own in the temporary directory, its name
 * beginning with [prefix], deleted with everything in it when [disposable]
 * is disposed -- a test's `testRootDisposable`, whether the test passed or
 * not, after everything registered later.
 */
fun temporaryDirectory(prefix: String, disposable: Disposable): Path {
    val directory = Files.createTempDirectory(prefix)
    Disposer.register(disposable) { NioFiles.deleteRecursively(directory) }
    return directory
}
