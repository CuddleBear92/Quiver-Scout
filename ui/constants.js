export const COL = {
  title: ['Project', 230, ''],
  game: ['Game', 220, ''],
  platform: ['Platform', 80, ''],
  method: ['Method', 110, ''],
  sources: ['Listed on', 180, ''],
  host: ['Site', 170, ''],
  released: ['Latest release', 125, 'date'],
  version: ['Version', 80, ''],
  pushed: ['Last push', 105, 'date'],
  runs_on: ['Runs on', 150, ''],
  added: ['Listed since', 115, 'date'],
  first_seen: ['First seen', 115, 'date'],
  same_app: ['App in Quiver', 120, ''],
  same_game: ['Game in Quiver', 120, ''],
  reason: ['Reason', 220, ''],
  note: ['Note', 220, ''],
  since: ['Since', 100, 'date'],
  by: ['By', 90, ''],
  state: ['Now', 120, ''],
  also_on: ['Also listed on', 200, ''],
  slug: ['Slug', 180, ''],
  link: ['Link', 120, ''],
  replacement: ['Possible replacement', 280, ''],
  checked: ['Link checked', 105, 'date'],
  stars: ['Stars', 70, 'num'],
  downloads: ['Downloads', 90, 'num'],
  players: ['Played (90 days)', 130, 'num'],
  score: ['Score', 60, 'num'],
  reports: ['Reports', 70, 'num'],
  quiver_app: ['Quiver app', 240, ''],
  posted: ['Posted', 95, 'date'],
  account: ['Account', 130, ''],
  post: ['Post', 430, ''],
  status: ['In the lists', 120, ''],
  likes: ['Likes', 60, 'num'],
  views: ['Views', 70, 'num'],
  acct: ['Account', 150, ''],
  acct_name: ['Name', 180, ''],
  posts_read: ['Posts read', 80, 'num'],
  posts_x: ['Posts on X', 80, 'num'],
  last_post: ['Last post', 125, 'date'],
  ago: ['Since', 70, ''],
  projects: ['Projects linked', 105, 'num'],
  in_quiver_n: ['In Quiver', 75, 'num'],
  missing_n: ['Missing', 70, 'num'],
  waiting_n: ['Waiting', 70, 'num'],
  black_n: ['Blacklisted', 80, 'num'],
  last_read: ['Last read', 125, 'date'],
  acct_status: ['Status', 300, ''],
  url: ['URL', 300, '']
};
export const ACCOUNT_COLUMNS = [
  'acct',
  'acct_name',
  'posts_read',
  'posts_x',
  'last_post',
  'ago',
  'projects',
  'in_quiver_n',
  'missing_n',
  'waiting_n',
  'black_n',
  'last_read',
  'acct_status'
];
export const TABS = {
  missing: [
    'Missing',
    [
      'title',
      'game',
      'platform',
      'method',
      'sources',
      'stars',
      'downloads',
      'players',
      'score',
      'reports',
      'released',
      'version',
      'pushed',
      'added',
      'first_seen',
      'runs_on',
      'same_app',
      'same_game',
      'link',
      'checked',
      'url'
    ]
  ],
  other: [
    'Other sites',
    [
      'title',
      'game',
      'host',
      'sources',
      'stars',
      'downloads',
      'released',
      'added',
      'first_seen',
      'runs_on',
      'link',
      'checked',
      'url'
    ]
  ],
  taken: [
    'Taken down',
    [
      'title',
      'game',
      'link',
      'checked',
      'replacement',
      'sources',
      'stars',
      'downloads',
      'players',
      'released',
      'pushed',
      'added',
      'same_app',
      'same_game',
      'url'
    ]
  ],
  waiting: [
    'Waiting',
    [
      'title',
      'game',
      'reason',
      'note',
      'stars',
      'downloads',
      'players',
      'score',
      'reports',
      'released',
      'version',
      'sources',
      'since',
      'by',
      'state',
      'runs_on',
      'link',
      'checked',
      'url'
    ]
  ],
  blacklist: [
    'Blacklist',
    ['title', 'game', 'reason', 'note', 'since', 'by', 'state', 'link', 'checked', 'url']
  ],
  linked: [
    'Linked',
    ['title', 'game', 'quiver_app', 'note', 'since', 'by', 'state', 'link', 'checked', 'url']
  ],
  quiver: [
    'In Quiver',
    [
      'title',
      'game',
      'stars',
      'downloads',
      'players',
      'score',
      'reports',
      'released',
      'version',
      'added',
      'also_on',
      'link',
      'checked',
      'slug',
      'url'
    ]
  ],
  twitter: ['Twitter/X', ['posted', 'account', 'game', 'status', 'post', 'likes', 'views', 'url']],
  qdown: [
    'Down in Quiver',
    [
      'title',
      'game',
      'link',
      'checked',
      'replacement',
      'stars',
      'downloads',
      'players',
      'released',
      'version',
      'added',
      'slug',
      'url'
    ]
  ]
};
export const DEFAULT_HIDDEN = {
  missing: ['pushed', 'first_seen', 'checked', 'same_game'],
  other: ['checked'],
  taken: ['same_game'],
  waiting: ['by', 'runs_on', 'checked'],
  blacklist: ['by', 'checked'],
  quiver: ['checked']
};
export const WAIT_REASONS = {
  host: 'Quiver must support its site first',
  source: 'No source code yet',
  release: 'No release file yet',
  other: 'Other'
};
export const BLACKLIST_REASONS = {
  launcher: 'Part of a launcher',
  official: 'Decent official PC port available',
  quality: 'Low quality',
  banned: 'Banned creator',
  decomp: 'Decomp only, not a port',
  piracy: 'Needs pirated or bundled game files',
  duplicate: 'Fork or duplicate of another project',
  notgame: 'Not a game (engine, library, tool)',
  abandoned: 'Abandoned, never released',
  unsafe: 'Unsafe (malware or suspicious files)',
  other: 'Other'
};
export const EXTERNAL = {
  recomplauncher: 'RecompLauncher',
  decompbuddy: 'Decomp Buddy',
  unbaked: 'unbaked',
  playported: 'PlayPorted',
  osgameclones: 'OSGameClones',
  clonedgames: 'Cloned Games',
  trilarion: 'OSGL',
  twitter: 'Twitter/X'
};
