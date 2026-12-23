"""Makes crates/app/layout.json: categories, pages and the settings on them.

Input (made from this PC's Windows by the other scripts): map.json (setting -> pages), grp.json (groups), pri.json (names of the text
resources), r?.jsonl (a read-only sweep). Only ids and resource NAMES go into the layout; the words come from Windows at run time.
"""
import json, glob, os, sys, collections, re
out, icons = sys.argv[1], sys.argv[2]
pri = json.load(open('pri.json', encoding='utf8')); m = json.load(open('map.json')); grp = json.load(open('grp.json'))
R = {}
for f in sorted(glob.glob('r?.jsonl')):
    for l in open(f, encoding='utf8'):
        r = json.loads(l); R[r['id']] = r
B = 'SystemSettings/Resources/'
CATS = [('system','monitor','PCSystem','System'),('devices','bluetooth','Devices','Bluetooth & devices'),('network','wifi','Network','Network & internet'),
 ('personal','paintbrush','Personalization','Personalisation'),('apps','layout-grid','Apps','Apps'),('accounts','user','Accounts','Accounts'),
 ('time','clock','TimeRegion','Time & language'),('gaming','gamepad-2','Gaming','Gaming'),('access','accessibility','EaseOfAccess','Accessibility'),
 ('privacy','shield','Privacy','Privacy & security'),('update','refresh-cw','Restore','Windows Update')]
# page | icon | ms-settings page | flags: lock = shown only, cap:x = app list from the consent store, native lists
T = '''system
PCSystemDisplay|monitor|display|native:display
Audio|volume-2|sound|native:sound
AppsNotifications|bell|notifications
Focus|focus|quiethours
PowerAndBattery|power|powersleep
StorageSenseStorageOverview|hard-drive|storagesense|native:drives
SystemComponents|component|system-components
SharedExperiences2|share-2|crossdevice
MultiTasking|panels-top-left|multitasking
Clipboard|clipboard|clipboard
RemoteDesktop|screen-share|remotedesktop|lock
Continuum|cast|project
OptionalFeatures|package-plus|optionalfeatures
AdvancedSystemSettings|wrench|developers
C2D|mouse-pointer-click|clicktodo
AIComponents|sparkles|aicomponents
Troubleshoot|life-buoy|troubleshoot
RestoreRestore|rotate-ccw-clock|recovery
Activate|key-round|activation|lock
About|info|about|native:about
devices
PCSystemBluetooth|bluetooth|bluetooth
Devices|plug|connecteddevices
DevicesPrinters|printer|printers
DevicesMobileDevices|smartphone|mobile-devices
DevicesCameras|camera|camera
PCSystemDeviceSettings|mouse|mousetouchpad
DevicesTouchpad|touchpad|devices-touchpad
DevicesTouch|hand|devices-touch
DevicesKeyboard|keyboard|devices-keyboard
DevicesPen|pen-tool|pen
RadialController|disc-3|wheel
PCSystemAutoPlay|disc|autoplay
Usb|usb|usb
network
NetworkWiFi|wifi|network-wifi|native:wifi
NetworkEthernet|ethernet-port|network-ethernet|native:cable
NetworkVPN|lock-keyhole|network-vpn
NetworkMobileHotspot|router|network-mobilehotspot
NetworkMobileBroadband|signal|network-cellular
NetworkAirplaneMode|plane|network-airplanemode
NetworkProxy|waypoints|network-proxy
NetworkDialup|phone|network-dialup
NetworkDirectAccess|link|network-directaccess
NetworkManageAdapterOptions|network|network-advancedsettings
personal
Background|image|personalization-background
Colors|palette|personalization-colors
Themes|swatch-book|themes
DevicesDL|lightbulb|personalization-lighting
LockScreen|lock|lockscreen
PersonalizationTextInput|square-pen|personalization-textinput
Start|layout-dashboard|personalization-start
Taskbar|panel-bottom|taskbar
Personalization60813048|menu|personalization-contextmenu
Fonts|type|fonts|native:fonts
UserIntent|user-cog|deviceusage
PersonalizeCopilot|bot|personalization-copilot
apps
InstalledApps|layout-list|appsfeatures|native:apps
AdvancedApps|sliders-horizontal|advanced-apps
AppsDefaults|app-window|defaultapps
AppsForWebsites|globe|appsforwebsites
AppActions|zap|appactions
AppUpdates|download|appupdate
Video|video|videoplayback
Startup|rocket|startupapps|native:startup
Resume|play|crossdevice
Maps|map|maps
accounts
AccountsPicture|circle-user|yourinfo
SignInOptions|key-round|signinoptions
AccountsEmailApp|mail|emailandaccounts
OtherUsers|users|otherusers
YourFamilyGroup|heart|family-group
AccountsSync|cloud-upload|backup
WorkAccess|briefcase|workplace|lock
PasskeysManagement|fingerprint-pattern|savedpasskeys
time
TimeRegionDateTime|calendar-clock|dateandtime
TimeRegionLanguage|languages|regionlanguage
TimeRegionSpelling|spell-check|typing
TimeRegionKeyboard|keyboard|keyboard-advanced
Speech|mic|speech
gaming
GameBar|gamepad-2|gaming-gamebar
GameDVR|circle-dot|gaming-gamedvr
GameMode|gauge|gaming-gamemode
GamingPosture|tv|gaming-fullscreen
access
EaseOfAccessTextSize|a-large-small|easeofaccess-display
EaseOfAccessVisualEffects|sparkles|easeofaccess-visualeffects
EaseOfAccessMousePointer|mouse-pointer-2|easeofaccess-mousepointer
EaseOfAccessTextCursor|text-cursor|easeofaccess-cursor
EaseOfAccessMagnifier|zoom-in|easeofaccess-magnifier
EaseOfAccessColorFilter|blend|easeofaccess-colorfilter
EaseOfAccessScreenTint|sun-dim|easeofaccess-screentint
EaseOfAccessHighContrast|contrast|easeofaccess-highcontrast
EaseOfAccessNarrator|audio-lines|easeofaccess-narrator
EaseOfAccessReadingAssist|book-open|easeofaccess-readingassist
EaseOfAccessHearingAids|ear|easeofaccess-hearingaids
EaseOfAccessAudio|volume-1|easeofaccess-audio
EaseOfAccessClosedCaptioning|captions|easeofaccess-closedcaptioning
EaseOfAccessSpeechRecognition|mic|easeofaccess-speechrecognition
EaseOfAccessKeyboard|keyboard|easeofaccess-keyboard
EaseOfAccessMouse|mouse|easeofaccess-mouse
EaseOfAccessEyeGaze|eye|easeofaccess-eyecontrol
privacy
WindowsDefender|shield-check|windowsdefender|lock
AppBrowserProtection|shield-half|windowsdefender|lock
SecurityDeviceProtection|cpu|windowsdefender|lock
SecurityVirusThreat|bug-off|windowsdefender|lock
SecurityBaselineCheck|list-checks|windowsdefender|lock
DeviceEncryption|lock|deviceencryption|lock
FindMyDevice|map-pinned|findmydevice
PrivacyGeneral|megaphone|privacy-general
PrivacySpeech|mic|privacy-speech
PrivacyPersonalization|pen-line|privacy-speechtyping
PrivacySIUFSettings|activity|privacy-feedback
PrivacyActivityHistory|rotate-ccw-clock|privacy-activityhistory
RationalizedSearchSettings|search|search-permissions
SearchPermissionsAndHistory|search-check|search-permissions
SearchIndex|folder-search|cortana-windowssearch
A9|scan-eye|recall
PrivacyLocation|map-pin|privacy-location|cap:location
PrivacyWebcam|camera|privacy-webcam|cap:webcam
PrivacyMicrophone|mic|privacy-microphone|cap:microphone
PrivacyVoiceActivation|audio-waveform|privacy-voiceactivation
PrivacyNotifications|bell|privacy-notifications|cap:userNotificationListener
PrivacyAccountInfo|user|privacy-accountinfo|cap:userAccountInformation
PrivacyContacts|contact|privacy-contacts|cap:contacts
PrivacyCalendar|calendar|privacy-calendar|cap:appointments
PrivacyPhoneCall|phone|privacy-phonecalls|cap:phoneCall
PrivacyCallHistory|phone-incoming|privacy-callhistory|cap:phoneCallHistory
PrivacyEmail|mail|privacy-email|cap:email
PrivacyTasks|list-todo|privacy-tasks|cap:userDataTasks
PrivacyMessaging|message-square|privacy-messaging|cap:chat
PrivacyRadios|radio|privacy-radios|cap:radios
PrivacyCustomPeripherals|plug|privacy-customdevices|cap:bluetoothSync
PrivacyAppDiagnostics|stethoscope|privacy-appdiagnostics|cap:appDiagnostics
PrivacyAppRequestedDownloads|cloud-download|privacy-automaticfiledownloads
PrivacyDocuments|file-text|privacy-documents|cap:documentsLibrary
PrivacyDownloadsFolder|folder-down|privacy-downloadsfolder|cap:downloadsFolder
PrivacyMusicLibrary|music|privacy-musiclibrary|cap:musicLibrary
PrivacyPictures|images|privacy-pictures|cap:picturesLibrary
PrivacyVideos|film|privacy-videos|cap:videosLibrary
PrivacyBroadFileSystemAccess|folder-open|privacy-broadfilesystemaccess|cap:broadFileSystemAccess
PrivacyGraphicsCaptureWithoutBorder|square-dashed|privacy-graphicscapturewithoutborder|cap:graphicsCaptureWithoutBorder
PrivacyGraphicsCaptureProgrammatic|monitor-dot|privacy-graphicscaptureprogrammatic|cap:graphicsCaptureProgrammatic
PrivacyMotionData|footprints|privacy-motion|cap:activity
PrivacyHumanPresence|person-standing|privacy-presencesensing|cap:humanPresence
PrivacyGaze|eye|privacy-eyetracker|cap:gazeInput
PrivacySystemAIModels|brain|privacy-systemaimodels|cap:systemAIModels
PrivacyForegroundTextAccess|scan-text|privacy-foregroundtextaccess|cap:foregroundTextAccess
PrivacyPasskeys|fingerprint-pattern|privacy-passkeys|lock
PrivacyBackgroundApps|layers|privacy-backgroundapps
CloudPC|cloud|privacy-cloudpc
update
RestoreMusUpdate|refresh-cw|windowsupdate
Flights|flask-conical|windowsinsider
RestoreOneBackup|archive|backup'''
SUF = ['/DisplayName','','2/DisplayName','_Group/DisplayName','_Group2/DisplayName','_ToggleRow/DisplayName','_Header/DisplayName','Title/Text','/Description','/Text','/Header','/Content']
DES = ['/AdditionalDescription','/Description','2/AdditionalDescription','_Group/AdditionalDescription','_Group2/AdditionalDescription']
WORDS = {'SystemSettings_Gaming_RecordedVideo_FrameRate': ['SystemSettings_Gaming_RecordedVideo_FrameRate_30fps/Content', 'SystemSettings_Gaming_RecordedVideo_FrameRate_60fps/Content']}
UNSURE = {'SystemSettings_Search_SafeSearchRadio', 'SystemSettings_Start_ChooseLayout', 'SystemSettings_Audio_VoiceTypingShortcut', 'SystemSettings_Accessibility_ColorFiltering_FilterType',
          'SystemSettings_Accessibility_ColorFilter_FilterType', 'SystemSettings_Accessibility_ScreenTint_TintType', 'SystemSettings_Connections_InternetSharingRadioType'}
EXTRA = {'SettingsPageStart': ['SystemSettings_Start_LayoutOptions_Pinned', 'SystemSettings_Start_LayoutOptions_Recent', 'SystemSettings_Start_LayoutOptions_All']}
# helpers of Windows' own page (filters, headings, buttons of its picture of the displays), no settings
JUNK = {'SystemSettings_' + x for x in ('AdvancedGraphics_SelectAppTypeOption AdvancedGraphics_AppListFilterBy AdvancedGraphics_AppListSearchFilter Display_ColorProfiles_ListFilterCollection Display_MonitorSelection Display_MultiMonitors '
  'Display_MonitorActions_ApplyCancel Display_AdvancedDisplaySettings Display_AdvancedColorSettings Display_AdvancedDisplaySettingsTargetSelection Display_AdvancedDisplaySettingsTargetSelectionAllTargets Display_ColorProfileSettingsTargetSelection '
  'BatterySaver_UsagePage_AppUsageSearchFilter2 EmissionMonitor_UsagePage_AppUsageSearchFilter StorageSense_AppLayoutOption StorageSense_SystemComponentsListOptions StorageSense_AppSizesListOptions Apps_StartupAppListOptions Users_PasskeysListOptions '
  'Audio_Devices_Flow Audio_VoiceTypingAdvancedOptions Audio_InputCollectionHeader Audio_OutputCollectionHeader CloudPC_LocalSystemDisplayL2Page CloudPC_LocalSystemDisplayL2Page2 CloudPC_LocalSystemSoundL2Page CloudPC_LocalSystemSoundL2Page2').split()}
NAMES = {'AppsNotifications': 'Notifications', 'AccountsEmailApp': 'Email & accounts', 'EaseOfAccessMousePointer': 'Mouse pointer and touch', 'EaseOfAccessSpeechRecognition': 'Speech'}
def first(x, suf, no=None):
    for s in suf:
        if (pri.get(B + x + s) or '').strip() and x + s != no: return x + s
alls = {s[len('SearchResources/'):].rsplit('/', 1)[0] for s in pri if s.startswith('SearchResources/')}
import xml.etree.ElementTree as E
srch = {}
for f in glob.glob(r'C:\Windows\ImmersiveControlPanel\Settings\AllSystemSettings*.xml'):
    for c in E.parse(f).getroot():
        fn = c.findtext('Filename') or ''
        k = fn[4:] if fn.startswith('AAA_') else fn
        if k not in alls: k = fn if fn in alls else None
        for p in c.iter('Path'):
            s = [n.text for n in p if n.get('Type') == 'Setting']
            if s and k: srch.setdefault(s[-1], k)
G = {(p, s): (g, par) for p, s, g, par in grp}
order = {s: i for i, s in enumerate(m)}
cats, cur, miss, n = [], None, set(), 0
drop = re.compile(r'(_Slice|_WCOS_|_SlicePM|UserGlobal_ExamplesText|_NoSubTitle)', re.I)
have = {os.path.basename(f)[:-4] for f in glob.glob(icons + '/*.svg')}
for line in T.splitlines():
    c = line.split('|')
    if len(c) == 1:
        k = next(x for x in CATS if x[0] == line)
        cur = {'id': k[0], 'icon': k[1], 'text': 'SettingsPageGroup' + k[2] + '/DisplayName', 'name': k[3], 'pages': []}; cats.append(cur); continue
    pid, ic, uri = 'SettingsPage' + c[0], c[1], c[2]; fl = c[3] if len(c) > 3 else ''
    if ic not in have: miss.add(ic)
    ss = sorted((s for s, ps in m.items() if pid in ps and not drop.search(s)), key=order.get)
    ss += EXTRA.get(pid, [])
    ss = [s for s in ss if s not in JUNK and not ('VoiceTyping' in s and pid == 'SettingsPageAudio')]
    # (Windows keeps voice typing with the sound settings; it belongs to speech)
    if pid == 'SettingsPageEaseOfAccessSpeechRecognition': ss += sorted((s for s in m if 'Audio_VoiceTyping' in s and s not in JUNK and s not in ss), key=order.get)
    rows = []
    for s in ss:
        r = R.get(s, {})
        if 'crashed' in r: pass
        t = first(s, SUF); d = first(s, DES, t); g = G.get((pid, s), ('', ''))[0]
        row = {'id': s}
        if t: row['t'] = t
        elif s in srch: row['s'] = srch[s]
        if d: row['d'] = d
        if s in WORDS: row['e'] = WORDS[s]
        # a slider whose steps are really choices with names we could not make sure of: shown, changed in Windows
        if s in UNSURE: row['x'] = True
        if s in srch: row['k'] = srch[s]
        gk = g and first(g, ['/GroupName', '/DisplayName', '', '/Header', '/Text', '/Title'])
        if not gk and g:
            gk = next((k[len(B):] for k in pri if k.startswith(B + g + '/') and 'InfoBar' not in k), None)
        if gk: row['g'] = gk
        rows.append(row)
    # a group's settings stay together, at the place of its first one
    at = {}
    for i, r in enumerate(rows): at.setdefault(r.get('g', ''), i)
    rows.sort(key=lambda r: at[r.get('g', '')])
    n += len(rows)
    pt = first(pid, ['/DisplayName', '/PageTitle', '/Title', ''])
    cur['pages'].append({'id': pid, 'icon': ic, 'uri': 'ms-settings:' + uri, 'text': pt or '', 'name': NAMES.get(c[0]) or re.sub(r'(?<=[a-z])(?=[A-Z])', ' ', c[0].replace('EaseOfAccess', '').replace('Privacy', '') or c[0]), 'lock': fl == 'lock',
      'cap': fl[4:] if fl.startswith('cap:') else '', 'native': fl[7:] if fl.startswith('native:') else '', 'settings': rows})
json.dump(cats, open(out, 'w'), separators=(',', ':'))
used = {r['id'] for c in cats for p in c['pages'] for r in p['settings']}
print('pages', sum(len(c['pages']) for c in cats), 'rows', n, 'distinct', len(used), 'missing icons', miss, 'no title page', [p['id'] for c in cats for p in c['pages'] if not p['text']])
left = [s for s in m if s not in used and R.get(s, {}).get('applicable') and not drop.search(s)]
print('applicable, not on a page of ours', len(left), left[:40]); print('size', os.path.getsize(out))
