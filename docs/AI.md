# DriveScope for AI assistants

DriveScope can answer an AI assistant's questions about your drives. You ask "check drive C and tell me what is useless", the assistant scans with DriveScope, reads the results and explains in your language what fills the drive, what each thing is, what can go and how.

It works with assistants that can start a program on your PC through the [Model Context Protocol](https://modelcontextprotocol.io) (MCP), such as Claude Desktop and Claude Code.

**The assistant can only look.** DriveScope gives it no way to delete, move or change a file. Some assistants have other tools that can, such as a terminal; those ask you by their own rules.

> [!NOTE]
> This is newer than DriveScope 1.8.0. Until the next release you need a program [built from source](../README.md#build-from-source).

## What the assistant gets to see

DriveScope itself uploads nothing. But what an assistant reads goes to the company that runs it, as everything in your chat does: **names of files, folders and applications, their sizes and dates, and when you last opened a program**. What is inside your files is never read. If a folder's name is private, add it to the folders to leave out in **Settings > Scanning** first.

Nothing is shared until you add DriveScope to an assistant yourself, as below.

## Set it up

The server is the program itself, started with `--mcp`. If you installed DriveScope in the usual place, it is `%LOCALAPPDATA%\DriveScope\DriveScope.exe`. The portable file works too.

### Claude Desktop

Open **Settings > Developer > Edit Config** and add this, with your own Windows user name in the path. Then quit Claude Desktop and open it again.

```json
{
  "mcpServers": {
    "drivescope": {
      "command": "C:\\Users\\YOU\\AppData\\Local\\DriveScope\\DriveScope.exe",
      "args": ["--mcp"]
    }
  }
}
```

### Claude Code

```powershell
claude mcp add --scope user drivescope -- "$env:LOCALAPPDATA\DriveScope\DriveScope.exe" --mcp
```

### Another assistant

Look for "MCP servers" in its settings and add a local (stdio) server with the program above as the command and `--mcp` as its only argument.

## Ask

- "Check drive C and tell me what I can clean up."
- "What is in D:\Games, and which of these games have I not opened for a long time?"
- "Why did my drive get so full since the last scan?"
- "Which large videos have I not changed for a year?"

The assistant is told how to report: largest first, what each thing is, what happens without it, and three groups: safe to clear, your decision, and leave alone. Assistants make mistakes, so read the path before you delete something. To remove files, select them in DriveScope's window, which moves them to the Recycle Bin. Remove programs in **Installed apps** in Windows.

## The tools

| Tool | What it answers |
|---|---|
| `list_drives` | Drives with their size, free space and Recycle Bin |
| `scan` | What fills a drive or folder, and what changed since the last scan in DriveScope's history |
| `explained` | Caches, build output, virtual disks and old Windows files it recognises, with the official way to clear each |
| `folder` | What is in one folder, largest first |
| `large_files` | Files over 200 MB, by folder or age |
| `applications` | Installed programs with their size and when Windows last saw them opened |

There is also a ready-made question, `check_space`, in assistants that show MCP prompts.

The instructions an assistant gets are in [`skills/drivescope/SKILL.md`](../skills/drivescope/SKILL.md). DriveScope sends them by itself. The file is also an agent skill, for assistants that use skills: copy the folder `skills/drivescope` to where yours keeps them (`~/.claude/skills` for Claude Code).

## Good to know

- **Last opened** comes from the record Windows keeps of programs started from the Start menu, the taskbar, the desktop or File Explorer. A game started by its launcher, or a program that runs in the background, has no record. That does not mean it is unused.
- Windows keeps no reliable date of last use for files and folders. Their date is the last change.
- A scan for an assistant is not added to the scan history, and it leaves out the folders you left out in Settings.
- It runs beside DriveScope's window, and ends with the assistant. Setup and updates end it, so that the program file can be replaced; restart the assistant afterwards.
