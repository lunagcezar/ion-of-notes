"use strict";

self.addEventListener("push", (event) => {
  event.waitUntil(self.registration.showNotification("ion-of-notes", {
    body: "There is new activity in your workspace.",
    tag: "workspace-comment",
  }));
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil((async () => {
    const workspace = new URL("/app", self.location.origin).href;
    const windows = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
    const existing = windows.find((client) => client.url === workspace);
    if (existing) return existing.focus();
    return self.clients.openWindow(workspace);
  })());
});
