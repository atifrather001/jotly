# Shared notebooks (OneDrive, iCloud Drive, Google Drive, Dropbox)

A shared notebook lives in a folder that a cloud service syncs, so you can open
the same notebook in Jotly on several computers (Mac and Windows) at once.
Edits show up on the other computers while Jotly is open there.

## Share a notebook

1. In the sidebar, point at the notebook and click the cloud icon.
2. Pick your OneDrive, iCloud Drive, Google Drive or Dropbox folder (or type
   the path of another synced folder).

Jotly creates `Jotly/<notebook name>` in that folder and keeps it up to date.

## Open it on another computer

1. Wait until the cloud service has downloaded the `Jotly` folder.
2. In Jotly's sidebar, click the cloud icon next to **Notebooks**
   ("Open shared notebook…"), then **Open** next to the notebook.

Settings > Shared notebooks shows every shared notebook, which computers use it,
when each was last active, and any problem (for example, the cloud folder is
not available because the cloud app isn't running).

## How fast is "live"?

Jotly writes a change to the folder within about a second and checks the
folder every two seconds. The rest is up to the cloud service, which has to
upload the file on one computer and download it on the other: usually a few
seconds with OneDrive and Dropbox, sometimes longer with iCloud Drive and
Google Drive. Both computers need to be online and the cloud app running.

For the quickest updates, keep the folder downloaded on each computer
(OneDrive: right-click > "Always keep on this device"; iCloud Drive: "Keep
Downloaded"; Google Drive: "Available offline").

## Editing on two computers at once

- Edits in different places of the same note are merged.
- If two computers change exactly the same words at the same time, both
  versions are kept next to each other, so nothing typed is lost.
- Title, pin, tags and trash: the most recent change wins.
- If a note you have open changes on another computer, the editor updates in
  place. If you're typing at that moment, your text and theirs are merged.
- Copies a cloud service makes after a clash (`note (1).json`,
  `note-PCNAME.json`, "conflicted copy") are merged and cleaned up
  automatically.

## Good to know

- Moving a note out of a shared notebook puts it in the trash on the other
  computers. Deleting a shared notebook only stops syncing it on that computer.
- Files in the Attachments panel are shared too. Each file is copied once into
  the notebook folder (`files/`) and into Jotly's file store on every computer
  that opens the notebook, so it takes space on each. Files added on two
  computers at once all end up on both.
- Encrypted notes sync, but can be decrypted only on the computer where they
  were encrypted.
- Don't edit the files inside the shared folder by hand. Each computer writes
  only to its own `devices/<id>` subfolder (attachment files are named by
  their content, so identical copies never conflict), so cloud services never have two
  computers writing the same file.
