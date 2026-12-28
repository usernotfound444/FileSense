# User guide

## Start a scan

Choose a drive and select Quick scan from Overview. Quick scans omit common system, application, game and dependency folders. Storage Analyzer offers deep and custom scans and incremental refresh of an indexed location. Deep scans can be large. Pause, resume or cancel from the progress banner.

The index is marked stale after an interrupted scan or when changes may have occurred while FileSense was closed. Refresh the affected location to reconcile it. Monitoring runs while the application is open.

## Review storage

Drive usage comes from Windows. Indexed logical size is the sum of file lengths. Estimated allocated size uses Windows allocation information for sparse and compressed files where available. Hard links, allocation rounding, unindexed files and filesystem metadata can make these values differ from physical usage.

## Manage files

Find duplicates after scanning, select copies to recycle and retain at least one verified copy. Smart Organizer previews moves and copies. Cleanup Center presents candidates for review. Protected and manual-review candidates cannot be recycled from that page. The confirmation dialog lists each proposed change.

Recovery Center can undo eligible unchanged moves and copies. Restore recycled files through the Windows Recycle Bin. Review both paths for interrupted operations.

## Automation and settings

New rules start in preview mode. Enable monitoring and explicitly activate an action only after reviewing the rule. Rules wait for files to stabilize and stop after queue overflow. Toggle monitoring to restart it.

Settings provides index size, integrity checking, compaction and relocation. Relocation retains the original database as a backup. Keep sufficient free space for maintenance and migration.
