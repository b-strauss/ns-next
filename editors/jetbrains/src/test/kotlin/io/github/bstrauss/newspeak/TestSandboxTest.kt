package io.github.bstrauss.newspeak

import com.intellij.ide.plugins.PluginManagerCore
import com.intellij.openapi.extensions.PluginId
import com.intellij.testFramework.fixtures.BasePlatformTestCase

/** The sandbox the tests' IDE starts from, as `build.gradle.kts` configures it. */
class TestSandboxTest : BasePlatformTestCase() {
    /**
     * The IDE's Code Provenance plugin starts a process of its own on the
     * directory of the first project a JVM opens: on Windows the first test
     * failed to delete that directory when it ended before the process. The
     * plugin is also held to be in the distribution, so that a renamed one
     * fails here instead of coming back unnoticed.
     */
    fun testTheCodeProvenancePluginIsDisabled() {
        val plugin = PluginId.getId("com.intellij.code.provenance")
        assertTrue("the distribution bundles $plugin", PluginManagerCore.plugins.any { bundled -> bundled.pluginId == plugin })
        assertTrue("$plugin is disabled in the test sandbox", PluginManagerCore.isDisabled(plugin))
    }
}
