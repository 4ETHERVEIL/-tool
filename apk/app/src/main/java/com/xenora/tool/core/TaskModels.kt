package com.xenora.tool.core

enum class TaskType(
    val number: String,
    val title: String,
    val subtitle: String,
    val description: String,
) {
    UNPACK(
        number = "01",
        title = "Unpack PAK",
        subtitle = "Extract files + manifest",
        description = "Open a Tencent / PUBG-style PAK from PAK_ORIGINAL and extract its files with a repack manifest into PAK_UNPACK.",
    ),
    REPACK(
        number = "02",
        title = "Repack PAK",
        subtitle = "Patch edited files into a PAK",
        description = "Apply compiled Lua or other edited files from EDITTED to a matching unpacked PAK, then write the patched archive into RESULT_PAK.",
    ),
    DECOMPILE(
        number = "03",
        title = "Decompile Lua",
        subtitle = "Recover readable Lua source",
        description = "Recover Lua 5.3 source from compiled Lua chunks in LUA_ORIGINAL and optionally PAK_UNPACK, mirrored into LUA_UNPACK.",
    ),
    COMPILE(
        number = "04",
        title = "Compile Lua",
        subtitle = "Build Lua 5.3 bytecode",
        description = "Compile edited .lua source from LUA_UNPACK into Lua 5.3 bytecode in EDITTED, ready for the repack step.",
    ),
}

/** Top-level tool picked on the Studio start screen. */
enum class ToolGroup(
    val label: String,
    val subtitle: String,
    val tasks: List<TaskType>,
) {
    PAK("PAK Tool", "Unpack & Repack", listOf(TaskType.UNPACK, TaskType.REPACK)),
    LUA("Lua Tool", "Decompile & Compile", listOf(TaskType.DECOMPILE, TaskType.COMPILE));

    companion object {
        fun of(task: TaskType): ToolGroup = if (task in PAK.tasks) PAK else LUA
    }
}

enum class MainTab(val label: String) {
    STUDIO("Studio"),
    FILES("Files"),
    SETTINGS("Settings"),
}

enum class TaskPhase {
    IDLE,
    RUNNING,
    SUCCESS,
    PARTIAL,
    FAILED,
    CANCELLED,
}

data class TaskRunState(
    val task: TaskType? = null,
    val phase: TaskPhase = TaskPhase.IDLE,
    val progress: Float? = null,
    val progressCurrent: Long = 0L,
    val progressTotal: Long? = null,
    val message: String = "",
    val result: EngineResult? = null,
    val failures: List<FailureRow> = emptyList(),
    val logs: List<String> = emptyList(),
    val startedAt: Long = 0L,
)
