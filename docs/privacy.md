# Privacy

- Claude's transcripts stay where Claude keeps them, and Nova reads them there.
  To start and search quickly, Nova keeps parts of them on this PC in
  `%APPDATA%/nova`: `chats-*.txt` holds each chat's title, details and last
  messages, and `search-index.bin` holds the text its search looks through. Neither
  is sent anywhere. You can delete both while Nova is closed: it builds them
  again. A chat you deleted leaves `chats-*.txt` the next time Nova starts.
- Chats with other providers are kept on this PC, in `chats.json` and the
  `chats` folder in `%APPDATA%/nova`, so they are listed again after a restart.
  Deleting such a chat in Nova moves its history to the Recycle Bin.
- Tokens are never logged or sent anywhere but Anthropic, and the session
  `.key` files are never read.
- A chat on a local model sends its prompts to that server's address only.
  Nova starts Claude Code for it without your Claude login, API keys and
  other Anthropic, Bedrock and Vertex variables, and with its optional traffic
  switched off. Two things still leave the computer: pages the agent
  fetches, and everything you send to an Ollama model whose name ends in
  `cloud`, which Ollama runs on its own servers. An http address to another
  computer is not encrypted. Nova asks each server for its model list; a key
  you set goes to that server alone and is kept with your API keys, not in
  `config.toml`. `%APPDATA%/nova/local-chats.json` notes which chats ran on
  which local model.
- A picture or video you ask for goes to the provider or server you picked, with
  the picture it starts from. Nova keeps the files it gets back in
  `%LOCALAPPDATA%/nova/made` until you delete them. While a provider's CLI
  makes one, Nova refuses everything it asks to do except use its image and
  video tools.
- Settings live in `%APPDATA%/nova/config.toml`. When Nova finds a settings file
  damaged, it keeps a copy next to it that ends in `.bad`.
- Privacy mode changes only what Nova draws, says to screen readers and puts in
  notifications; saved files and what agents get stay as they are. For **When
  sharing**, Windows tells Nova when a window opens or closes, and Nova reads
  that window's title, kind and program name to know a sharing bar, and waits
  for the title of one that has none yet. It keeps
  and sends none of it, and never looks unless When sharing is chosen while it
  runs.
- **Let other local apps show and answer chats** is off by default. On, Nova
  listens on this PC only (127.0.0.1) and writes a random key, new each time, to
  `%APPDATA%/nova/status-channel.json`, which only your user account can open.
  A program with that key gets the title, project folder name, provider, model
  and status of the chats Nova runs, the open permission request (up to 300
  characters of it) or question, and your usage limits with the name of each
  login, never messages, files or keys. It can also answer those requests. So
  any program that runs as you, an agent's own commands too, could allow a
  request while the switch is on. Off, or quitting Nova, ends every connection
  and deletes the file. Nova sends none of it off this PC.
- An extra login of Codex, opencode, Copilot, Gemini, Qwen or Grok has its own
  folder in `%APPDATA%/nova/accounts`, where the CLI itself keeps the sign-in.
  Nova copies your settings and instruction files for that CLI into it and links
  folders such as skills; a key you wrote into those settings, for example for
  an MCP server, is copied with them. Nova never copies a sign-in. It reads each
  login's own files on this PC to see whether it is signed in, on which Claude or
  Codex plan, and whether it is a subscription or an API key, and keeps none of the
  tokens. For a Claude login it only checks that an account is named in that
  login's `.claude.json`. The plan name Kiro gives with its usage is kept in
  `plans.json` in Nova's settings folder. Removing a login leaves its folder.
- `%APPDATA%/nova/cards.json` notes which login each chat runs on.
- The Devices tab of the Manage card reads the system, processor, memory, disk,
  graphics, uptime and Claude version of this computer and of the remotes you
  added, over the same `ssh` and `wsl.exe` your chats use, and the same kind of
  details from phones through `adb` or Apple's `devicectl`. `adb` leaves its own
  small server running on this computer. Nova looks only when you open the tab
  or refresh it, keeps what it finds in memory and sends it nowhere.
- An SSH password you type stays in Nova's memory until Nova quits or the
  server refuses it. It is never written to `config.toml`, logs or notices and
  answers only the same question again, never a request for a one-time code. It
  is never put on a command line; `ssh` gets it from Nova over a local
  connection that only answers with a per-run token.
- Each chat Nova starts on this PC gets Nova's own tools: the preview's
  seven, and the chat-to-chat ones while Chats can call other chats is on or the
  chat is a project's coordinator. `make_image` and `make_video` are added when
  something you have can make pictures or video. A chat another chat started gets
  `thread_result`, and a coordinator `task_list`. The results, running checks and
  tasks are kept in `%APPDATA%/nova/team.json` on this PC.
  They reach Nova over a connection on this PC only (127.0.0.1) with a token
  for that chat alone, which ends when the chat does. A chat started with the
  switch off can only use the preview tools and those two. On a Mac with Xcode every chat also
  gets eight iOS Simulator tools.
- The iOS Simulator view reads the simulator's screen, never your Mac's, and
  only while it is on screen. A picture an agent takes there is sent to the model
  like any image and deleted from your temp folder. Taps and typed text go
  through AXe, a program on your Mac that you install yourself; Nova passes it
  the text over standard input, not on the command line.
- The preview is an Edge WebView2 with its own profile in
  `%APPDATA%\nova\webview`, separate from your browser. A web link you click in a
  chat loads there unless you turn that off in Settings; claude.ai, claude.com
  and sign-in links open in your browser. A screenshot the agent
  takes is saved in your temp folder and sent to the model like any image.
  A page an agent reads there is sent to the model as text, without password
  values, and marked as data from a web page. Sign-ins stay in that profile
  until you sign out on the site or delete the folder.
- An agent has its own tab there and cannot see yours unless you share one
  with the eye button. It uses the same profile, so it acts with your sign-in
  on a site you signed in to. For that reason Nova asks before an agent reads
  a website for the first time in a chat, and before every click or typed text
  on one. Local addresses and files do not ask.
- In your own preview tabs Nova remembers which text box you last clicked, only
  in that page, so that Insert on a draft can fill it. What the box holds is
  not sent anywhere, and the agent is not told what you insert.
- When you mark up a page in the preview, only the parts you put a note on go
  to the model, when you send the message: the note, the page's address and
  title, and the element's selector, text, shortened HTML, size and styles,
  marked as data from a web page. What a password or other field holds is left
  out, also from the picture of the element: Nova takes none when a filled-in
  field is in it. Pictures are kept with the other pictures of your chats in
  `%LOCALAPPDATA%\nova\shots` and deleted after 30 days. Nothing is added to a
  page until you turn the mode on there.
- A page an MCP server shows in a chat runs in a private WebView2 profile that
  shares nothing with the preview or your browser and is not kept. It can load
  from and send to only the sites its server declares; with none declared it has
  no network. It gets the tool's input and result, Nova's version, the light or
  dark look and how tall it may be, and no camera, microphone, location or clipboard.
- Dictation and voice chat turn speech into text with a Whisper model that
  runs on this PC; no audio leaves it. The model is downloaded once from
  huggingface.co. The microphone is open only while the mic button shows the
  listening orb, or while you hold the keys that control your computer by voice.
  Voice chat reads replies with the Windows voice, also on this PC.
- Control by voice sends what you said, a picture of your main screen before each
  step, and the phrases and last 8 requests it keeps to Claude Haiku on your
  plan. Those phrases and requests are in `%APPDATA%\nova\voice.json`; say "forget
  everything", or delete the file, to clear them. Short commands it knows send
  nothing.
- Dispatch from phone runs `claude remote-control`, so sessions started from
  your phone run on this PC in the bar's folder with the bar's permission
  mode. With **Dispatch into: All projects** they can also run in the folders
  of your projects.
- Remote control on by default (Settings > New agents, off until you turn it
  on) lets the Claude app and claude.ai/code see and continue each chat it
  covers. Nova reads the `.git` file of a chat's folder to tell which project
  a worktree belongs to.
- With Settings > Behaviour > Computer use on, a chat can take screenshots of
  your main screen and act in your apps. Each screenshot is sent to that
  chat's model like any image, so whatever is on screen goes with it; the
  file in your temp folder is deleted as soon as it is sent. Nova takes a
  screenshot only when a chat asks for one or has just acted.
- With Settings > Behaviour > Claude Artifacts on, Claude Code can upload a page
  to claude.ai after you allow it. The page is private to you until you share it.
  The switch is off by default.
- For the compaction switch in Settings > Behaviour, Nova reads the
  auto-compact window from Claude Code's settings files and the compaction
  limit from Codex's and Grok's `config.toml`. It writes none of them; Gemini
  and Qwen get a small defaults file of Nova's own in `%APPDATA%/nova`.
- An image a reply names by a web address is downloaded from that address.
- A picture a tool sends back to an agent (a screenshot, an image file it
  read) is copied from the session file to `%LOCALAPPDATA%/nova/shots` when
  you open the chat, so it can show the picture. Copies older than 30 days are
  deleted when Nova starts.
- With Settings > New agents > Open Chrome when a chat needs it on (off by
  default), Nova looks at the names of the running programs to see whether a
  browser runs, and opens `claude.ai/chrome` in Chrome when a chat needs one.
- The Chrome view shows the newest of those pictures from a Claude in Chrome
  call and keeps it in memory only, until the chat is closed or rests. Nova
  never captures the Chrome window itself and never sends it input; a click on
  the picture reads the titles of your open windows to find Chrome.
- While a schedule waits for a failed CI run, a comment or an issue, Nova asks
  GitHub about the folder's repository once a minute through `gh`.
- A cloud session of Codex, Kiro or Copilot runs on that company's servers. Nova
  sends it your prompt, and for Kiro the name of the folder's GitHub repository.
- A Claude cloud session runs on Anthropic's servers: Claude Code uploads the
  folder's repository to start it, as `claude --cloud` does in a terminal.
- Diff tab comments and card sizes are saved in `%APPDATA%/nova`.
- Shared memory files stay in the project's `.nova/context` folder. Nova's
  permission rules (`rules.toml`), the outcome log (`outcomes.log`), and the
  records of what Nova shared or wrote for other CLIs (`shared.json`,
  `instructions.json`) are in `%APPDATA%/nova`; the two records hold
  fingerprints, not the contents of a server's settings.
- When the window stands still for 0.4 seconds or longer, the log in
  `%APPDATA%/nova/logs` says for how long and in which step of Nova, with
  nothing from your chats.
- Long-term notes are off until you choose a folder. Nova then reads the `.md`
  files in it on this PC, only when you or an agent search or read them or you
  open the Vault layout, and
  keeps their text in memory while it runs. Names that start with a dot, links,
  and the subfolders you exclude are never read. An agent gets the short parts
  its search finds and the notes it opens, so its provider gets them too. Keys
  and passwords Nova recognizes are starred first, and so is what privacy mode
  hides while it is on. The Vault layout keeps the
  place of each star, with the paths of the notes, in `vault-places.json`.
  Proposed notes wait in `notes-proposals.json` and
  `notes-drafts` in `%APPDATA%/nova`.
- **Learn from mistakes** is off by default. On, Nova sends short parts of a chat
  to Anthropic (Claude Haiku, with your own Claude login) when a turn ends: each
  follow-up you typed of four words or more, with the end of what the agent had
  said before it, a command that failed with the end of its output and the one
  that then worked, a checker's faults, the chat's title, the end of the agent's
  last message, and your known lessons. This also happens for chats on other providers and local models.
  Keys and passwords Nova recognizes are starred first, and the output of
  commands and tools that read the web is left out. At most 40 such calls are
  made a day, 30 of them for plain follow-ups. Lessons are kept in
  `%APPDATA%/nova/lessons.json`; the ones you accept go to the provider of each
  chat they are told to.
- **Search by meaning**, off until you download it, ranks notes and shared memory with a small
  model (minishlab/potion-base-8M, MIT licence) that runs on this PC; no note or
  search leaves it. The two files, 31 MB, come once from huggingface.co and are
  kept only if their SHA-256 matches the one built into Nova. **Remove** deletes
  them.
- Continuing a chat on another provider sends that chat's messages to the
  provider you pick, or to the next one in your list when the switch is on.
- Asking another model with `@` in a chat sends that chat's last messages to the
  model you name. A second opinion sends your last request, the reply and the
  names of the changed files, and that model reads the changes in the folder.
- A settings backup stays where you save it. It holds folder paths, project names
  and `NOVA.md`, and no logins, keys, environment variables or chats.
- Project budgets and replays read the session files on this PC and send nothing.
- The cost estimate, off by default, reads the open chat's own session files on
  this computer and uses a price list built into Nova. It sends nothing.
- Usage history reads the session files of the other provider CLIs on this
  PC and sends nothing.
- The System card reads this computer's load and, for every running process,
  its number, its parent, when it started and what it uses, to add up what each
  chat started. It reads no command lines or file names, keeps nothing on disk,
  sends nothing, and stops when the card closes.
- The Browse page of the Library card's Skills tab downloads the public skill list from
  skills.sh when you open it. The card's search box looks only at lists on this PC; the words go to
  skills.sh or the MCP registry only when you pick the row that searches there. Install
  runs `npx skills add`, which downloads that skill from GitHub, with its
  telemetry switched off.
- Source control keeps its list of GitHub pull requests and issues in
  `%APPDATA%/nova/pulls.json`: number, title, state, project folder and the
  chat's title. While the tab is open, the GitHub CLI (`gh`) asks GitHub for
  their titles and states with your own sign-in. Worktrees only runs `git` on
  this PC.
- A pull request you open is read through `gh` with your own sign-in. Comments
  you have not sent and your viewed marks stay in `%APPDATA%/nova/reviews.json`.
  Only **Submit review** sends them to GitHub. **Review with an agent** gives the
  pull request's title and description to the model of the new chat.
- The New issue form reads your repositories' labels, people, milestones and
  templates through `gh`. Its draft stays in `%APPDATA%/nova/issue.json` until
  **Create issue** sends it to GitHub. If one of these two files is damaged, a
  copy stays next to it as `reviews.json.bad` or `issue.json.bad`.
- Release notes download Claude Code's public changelog and send nothing about
  you. Feedback only opens a link in your browser; nothing is sent until you
  submit the issue on GitHub.
- Report a bug shows you its whole text first. Of Nova's log it keeps only the
  time and kind of an error and where Nova crashed, never chat titles, messages,
  folders or what an agent printed, and your user name, computer name, paths,
  email addresses and keys are replaced. **Open issue** copies the text and puts
  only the versions, system and window size in the link.
