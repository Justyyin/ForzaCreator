# Assistant

Chat with Claude, Codex or Gemini and let them work on your mod.

## Setting up

The page uses the command line program of the provider, with your own account. ForzaCreator asks for no keys and stores none.

| Provider | Install | Sign in |
|---|---|---|
| Claude | `curl -fsSL https://claude.ai/install.sh` piped to `bash` | `claude auth login` |
| Codex | `npm install -g @openai/codex` | `codex login` |
| Gemini | `npm install -g @google/gemini-cli` | `gemini` |

Run these in the terminal, then click **Check again**. What it costs depends on your plan with the provider. Google replaced Gemini CLI for free accounts in June 2026.

## Chat

Choose the provider and the working folder, write what you need and press Enter. **Stop** ends the work at once. The steps and the changed files are shown below the answer.

Without **May change files** the program is told to only read. With it, it may change files in the working folder, without asking for each one. Keep a copy of important files.

## Tasks

Write down what has to be done. **Run all open** works through the list, one task after the other, and stops at the first that fails.

## Obsidian

Choose your vault, and everything is written down as notes in its folder **ForzaCreator**: each chat with question, answer, steps and changed files, the list of tasks, and a diary of saved files. Notes are only added to, and other notes and the settings of Obsidian are never touched.

## Good to know

- What you write, and the files the assistant reads, are sent to the provider.
- Answers can be wrong. Check a mod with the **Mod Validator** before you share it.
- The programs know little about the binary formats of the games. They help most with XML, lists, texts and plans.
