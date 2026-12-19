# Privacy

Nido has no telemetry or analytics. Chats using the bundled runtime are processed on your
Mac. The Marketplace and optional model providers use the connections described below.

## Network connections

- **Hugging Face** receives catalog searches, model requests, and downloads. Downloads can
  be served by its file delivery infrastructure. If you add a Hugging Face token for gated
  models, Nido uses it to authenticate requests to Hugging Face.
- **Nido's bundled runtime** receives prompts and the relevant conversation context over the
  Mac's loopback interface. Image data, extracted document passages, and selected folder
  excerpts are processed on your Mac.
- **Optional providers** receive model-list and connection requests, and chat requests when
  selected for a conversation. A chat request includes the model, generation options, and
  the conversation context needed for the answer. Any API key you configure is sent to that
  provider for authentication. A provider with an address outside your Mac can receive this
  data over the network and apply its own logging and retention policies. Plain HTTP does
  not encrypt traffic in transit. Nido limits chats with images, documents, and folder
  context to its bundled runtime.
- **Links you open** go to your default browser. Those websites handle the resulting visits.

## Data stored on your Mac

| Data | Default location |
|---|---|
| Conversations, messages, saved attachments, source excerpts, folder references, settings, catalog cache, and model and provider records | `~/Library/Application Support/io.github.clempellegry.nido/nido.db` |
| Downloaded models and partial downloads | `~/Library/Application Support/io.github.clempellegry.nido/models`, or the location chosen in **Settings → Models & Storage** |
| Diagnostic logs | `~/Library/Logs/io.github.clempellegry.nido`, accessible from **Settings → About → Open Logs Folder** |
| Hugging Face token and provider API keys | macOS Keychain, under service `io.github.nido` |

The database stores chat data in ordinary local files. The protection of those files depends
on your macOS account and disk settings. Files you import as models stay in their original
locations. The originals of attached documents and files also remain where you selected
them. Markdown exports are saved wherever you choose.

## Deleting data

- **Conversation**. Choose **Delete Chat…** to remove the chat, its messages, and saved
  attachments from Nido's database. Removing a context folder stops future reads of that
  folder. Saved excerpts from previous answers can remain with the chat. Nido leaves source
  files and exported Markdown on disk.
- **Model**. Delete a downloaded model from the installed-model list. **Remove from Nido**
  unregisters an imported GGUF and leaves its original files on disk.
- **Credentials**. Choose **Remove Token** in **Settings → Models & Storage** to remove the
  Hugging Face token. Use **Remove the stored key** when editing a provider or remove the
  provider itself to remove its API key from the Keychain. Revoke a credential at the issuing
  service if you also want to invalidate it there.
- **App and all local data**. Remove the stored credentials in Nido, turn off **Launch at
  login** if enabled, and quit Nido. Move Nido from Applications to the Trash. To remove its
  local records, logs, and default model files, also move the Application Support and Logs
  folders identified above to the Trash. Check any custom download folders for model files
  you want to delete. If you already removed the app, use Keychain Access to find Nido's
  entries under `io.github.nido`. The accounts are `huggingface-token` and
  `provider-<id>`.

These steps are ordinary file and database deletion. Backups, exports, original files,
and copies held by a provider remain subject to the controls of the app or service that
holds them.
