# Copying a phone's folders to Hearth: a plan

Asked about on 2026-12-24 (as MEGA's app has it), and decided the same
day: not needed, neither folders nor photos. Kept for reference; nothing is
built. One way first: what is in a chosen folder is copied to a folder in
Hearth. Nothing is deleted or changed on the phone, and a file deleted on
the phone stays in Hearth. Both ways would come later, on the sync engine.

## What each system allows

- Android: a folder is picked once with the system's picker and stays
  readable. The app is woken from time to time (WorkManager, every 15
  minutes at the soonest, later when the phone sleeps). Changes in photos
  and videos can wake it sooner. Makers that stop apps to save battery
  delay it.
- iPhone: a folder picked in the Files picker stays readable through a
  bookmark. It is looked through when the app is open and when iOS grants a
  moment in the background (BGAppRefreshTask, BGProcessingTask), which it
  does by its own judgement and not after the app was swiped away. Uploads
  handed to a background URLSession go on without the app. A copy the
  person starts can also be finished in the background with its progress
  shown (BGContinuedProcessingTask, iOS 26). Never constant.
- iPhone photos: Apple's background upload extension (iOS 26.1; replaced by
  a new form in iOS 27) needs access to the whole photo library, and its
  server address (BackgroundUploadURLBase) is written into the app when it
  is built. Hearth's address is each household's own, so it may not work
  for Hearth at all. To be settled before promising it.

## Steps

1. The shared core: which files of a folder are new or changed since the
   last look (path, size, time), the queue that exists for uploads, the
   same name in Hearth never written over without its version kept.
2. Android: Folders to copy in Settings (pick a folder, a place in Hearth,
   only on Wi-Fi, only while charging), the last copy's time and what
   failed, a Copy now.
3. iPhone: the same screen, saying when it last ran and that iOS picks the
   times.
4. Photos on Android with the same queue; on the iPhone only after the
   question above has an answer.
