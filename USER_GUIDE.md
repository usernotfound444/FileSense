# User guide

## Scan and explore

Choose a drive on Overview and select **Scan drive**. For a smaller location, open Storage Analyzer, choose a folder and select **Scan location**. Progress and cancellation are available while scanning. Inaccessible entries are skipped and redirects are excluded. Folder sizes represent logical bytes.

Select a folder in the map or list to navigate. Search supports plain names and filters such as `type:PDFs`, `ext:zip`, `size:>1GB`, `path:Downloads` and `modified:today`. Date filters also accept `week` and `month`. Select the folder or copy icon beside a result to open its location or copy its path.

## Duplicates

After scanning, select **Find duplicates**. FileSense compares size, partial hashes and full BLAKE3 hashes. Select copies to recycle while keeping at least one copy in each group. The backend verifies retained content again before recycling.

## Organize and clean up

Choose existing source and destination folders in Smart Organizer. Set filters and conflict handling, then review the proposed operations. The single-file form also supports renaming. Cleanup Center lists candidates and reasons. Empty folders and duplicate candidates require manual review through Explorer or Duplicate Finder. Large or old files may still be important.

## Automation

Create a rule with separate existing watch and destination folders. New rules start in preview mode. Enable monitoring and keep FileSense open to receive proposals. Activate automatic moves only after reviewing the rule. Files must remain stable before a rule processes them. Rules cannot watch their own destinations or create cycles.

## Recovery

Open Recovery Center to undo eligible operations. Undo is blocked if the destination changed or the original path is occupied. Recycled files can be restored from the Windows Recycle Bin. For interrupted operations inspect both paths in Activity History before taking action.

## Settings

Choose a theme, configure exclusions and protected folders, set default scan locations, and adjust the hashing worker limit. Clearing the index removes cached metadata only. Activity export creates a new JSON file.

