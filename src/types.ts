export interface FileRow { path: string; name: string; ext: string; category: string; size: number; modified: number; created: number; isDir: boolean; allocated: number | null }
export interface Drive { name: string; path: string; filesystem: string; total: number; free: number }
export interface Overview { indexed: number; bytes: number; allocatedEstimate:number; duplicateCount: number; reclaimable: number; categories: { category: string; size: number; count: number }[]; recent: FileRow[]; largest: FileRow[] }
export interface Settings { theme: 'dark' | 'light' | 'system'; exclusions: string[]; protected: string[]; defaultLocations: string[]; maxWorkers: number; automationEnabled: boolean; indexingEnabled: boolean; notifications: boolean }
export interface Progress { kind: string; count: number; path: string; done: boolean; message: string | null; stats?: { files:number; folders:number; bytes:number; skipped:number; errors:number; elapsedMs:number; paused:boolean } | null }
export interface IndexHealth { path:string; status:string; detail:string; mode:string }
export interface IndexStorage { path:string; databaseBytes:number; walBytes:number; sharedBytes:number; integrity:string }
export type ScanMode = 'quick' | 'deep' | 'custom' | 'incremental'
export interface Request { source: string; destination: string; kind: string; retain?: string | null }
export interface Preview { token: string; items: { source: string; destination: string; kind: string; reason: string }[] }
export interface Operation { id: string; timestamp: number; kind: string; original: string; destination: string; status: string; error: string | null; undoEligible: boolean }
export interface Group { hash: string; files: FileRow[]; size: number }
export interface Candidate { file: FileRow; risk: string; reason: string }
export interface Rule { id: string; name: string; source: string; destination: string; extension: string; enabled: boolean; preview: boolean; conflict: string; action: string; trigger: string }
export type Page = 'Overview' | 'Storage Analyzer' | 'Duplicate Finder' | 'Smart Organizer' | 'File Search' | 'Cleanup Center' | 'Automation' | 'Recovery Center' | 'Activity History' | 'Settings'

