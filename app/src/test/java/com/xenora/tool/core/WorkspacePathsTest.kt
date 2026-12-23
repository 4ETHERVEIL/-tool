package com.xenora.tool.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WorkspacePathsTest {

    @Test
    fun sixFoldersAreExactAndCaseSensitive() {
        assertEquals(
            listOf(
                "PAK_ORIGINAL",
                "PAK_UNPACK",
                "LUA_ORIGINAL",
                "LUA_UNPACK",
                "EDITTED",
                "RESULT_PAK",
            ),
            WorkspacePaths.FOLDERS,
        )
        assertEquals(6, WorkspacePaths.FOLDERS.toSet().size)
    }

    @Test
    fun splitExtensionHandlesDotfilesAndExtensions() {
        assertEquals("game" to ".pak", WorkspacePaths.splitExtension("game.pak"))
        assertEquals("archive.tar" to ".gz", WorkspacePaths.splitExtension("archive.tar.gz"))
        assertEquals(".hidden" to "", WorkspacePaths.splitExtension(".hidden"))
        assertEquals("noext" to "", WorkspacePaths.splitExtension("noext"))
    }

    @Test
    fun extensionChecksIgnoreCase() {
        assertTrue(WorkspacePaths.hasExtension("Chunk.LUAC", "lua", "luac"))
        assertTrue(WorkspacePaths.isLuaChunk("script.lua"))
        assertFalse(WorkspacePaths.isLuaSource("script.luac"))
        assertFalse(WorkspacePaths.hasExtension("readme.txt", "pak"))
    }

    @Test
    fun sanitizeRemovesSeparatorsAndReservedNames() {
        assertEquals("a_b_c.pak", WorkspacePaths.sanitizeFileName("a/b\\c.pak"))
        assertEquals("_CON.pak", WorkspacePaths.sanitizeFileName("CON.pak"))
        assertEquals("fallback", WorkspacePaths.sanitizeFileName("...", "fallback"))
    }

    @Test
    fun uniqueFileNameAddsCounterBeforeExtension() {
        val existing = setOf("game.pak", "game (1).pak")
        val name = WorkspacePaths.uniqueFileName("game.pak") { it in existing }
        assertEquals("game (2).pak", name)
    }

    @Test
    fun normalizeRelativeUsesForwardSlashes() {
        assertEquals("PAK_UNPACK/a/b.lua", WorkspacePaths.normalizeRelative("/PAK_UNPACK\\\\a//b.lua"))
    }
}
