import init from './pkg/frontend.js'
init().catch(() => {
  document.querySelector("main").textContent = "Could not load the reader. Refresh to try again."
})
