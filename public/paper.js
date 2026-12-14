const $ = selector => document.querySelector(selector)
const main = $('main')
const dialog = $('dialog')
const content = $('#content')
const storageKey = '200yearsago.saved.v1'
let refreshTimer, deadline = Infinity, saved = []

function el(tag, className, label) {
  const node = document.createElement(tag)
  if (className) node.className = className
  if (label) node.textContent = label
  return node
}

function icon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  const use = document.createElementNS(svg.namespaceURI, 'use')
  use.setAttribute('href', '#' + name)
  svg.setAttribute('aria-hidden', 'true')
  svg.append(use)
  return svg
}

function button(label, action, className) {
  const node = el('button', className, label)
  node.onclick = action
  return node
}

function displayDate(day) {
  return new Date(day + 'T00:00:00Z').toLocaleDateString('en-GB', {
    dateStyle: 'full', timeZone: 'UTC'
  })
}

function key(item) {
  return [item.day, item.paper, item.title].join('|')
}

function updateMarks() {
  $('#count').textContent = saved.length ? ' (' + saved.length + ')' : ''
  document.querySelectorAll('.save').forEach(node => {
    const active = saved.some(a => key(a) === node.dataset.key)
    node.setAttribute('aria-pressed', String(active))
    node.title = active ? 'Remove from saved' : 'Save article'
    node.setAttribute('aria-label', node.title + ' — ' + node.dataset.title)
    if (node.lastElementChild.tagName === 'SPAN') {
      node.lastElementChild.textContent = active ? 'Saved' : 'Save article'
    }
  })
}

function saveButton(item, full = false) {
  const node = button('', () => {
    const rest = saved.filter(a => key(a) !== key(item))
    const updated = rest.length === saved.length ? [item, ...saved] : rest
    try {
      localStorage.setItem(storageKey, JSON.stringify(updated))
      saved = updated
      updateMarks()
      if (content.querySelector('.savedList')) showSaved()
    } catch {
      alert('Could not update saved articles. Check storage settings for this site.')
    }
  }, 'save')
  node.dataset.key = key(item)
  node.dataset.title = item.title
  node.append(icon('bookmark'))
  if (full) node.append(el('span'))
  return node
}

function show(...nodes) {
  content.replaceChildren(...nodes)
  if (!dialog.open) dialog.showModal()
  else dialog.querySelector('button').focus()
  dialog.scrollTop = 0
  updateMarks()
}

function showSaved() {
  const title = el('h2', '', 'Saved articles')
  title.id = 'dialogTitle'
  const list = el('div', 'savedList')
  if (!saved.length) {
    list.append(el('p', '', 'Select the bookmark beside an article to keep it here, even after tomorrow’s edition arrives.'))
  }
  for (const item of saved) {
    const row = el('div')
    const open = button(item.title, () => read(item, true))
    open.append(el('small', '', item.paper + ' · ' + displayDate(item.day)))
    row.append(open, saveButton(item))
    list.append(row)
  }
  show(title, list)
}

function locationLine(item) {
  const place = item.place === item.country ? item.country : item.place + ', ' + item.country
  return el('div', 'place', place)
}

function read(item, fromSaved = false) {
  const article = el('article', 'reading')
  const title = el('h2', '', item.title)
  title.id = 'dialogTitle'
  if (fromSaved) article.append(button('← Saved articles', showSaved, 'back'))
  article.append(locationLine(item), title, el('div', 'paper', item.paper),
    el('div', 'credit', displayDate(item.day) + ' · ' + item.kind))
  for (const part of item.text.split(/\n+/)) {
    const para = el('p', '', part)
    para.lang = item.lang
    article.append(para)
  }
  const actions = el('div', 'actions')
  const source = el('a', '', 'View source ↗')
  source.href = item.url
  source.target = '_blank'
  source.rel = 'noopener noreferrer'
  actions.append(source, saveButton(item, true))
  article.append(actions)
  show(article)
}

function clipping(item, lead = false) {
  const block = el('article', lead ? 'lead' : '')
  const open = () => read(item)
  if (lead) {
    const image = el('img')
    image.src = '/ship.webp'
    image.alt = 'Illustration of a sailing ship leaving harbour'
    image.width = 1774
    image.height = 887
    image.fetchPriority = 'high'
    image.onclick = open
    block.append(image)
  }
  const heading = el('h2')
  heading.append(button(item.title, open))
  const excerpt = el('p')
  excerpt.lang = item.lang
  const words = item.text.split(/\s+/)
  const limit = lead ? 54 : 33
  const opening = item.text.split('\n')[0]
  excerpt.textContent = opening.split(/\s+/).length <= limit + 8 && opening.length > 110
    ? opening
    : words.slice(0, limit).join(' ') + (words.length > limit ? '…' : '')
  const actions = el('div', 'actions')
  const link = button('Read article', open)
  link.setAttribute('aria-label', 'Read article — ' + item.title)
  link.append(icon('arrow'))
  actions.append(link, saveButton(item))
  block.append(locationLine(item), heading, el('div', 'paper', item.paper), excerpt, actions)
  return block
}

function publish({date, articles}) {
  $('#date').textContent = date ? displayDate(date) : 'Leap Day'
  $('#date').dateTime = date || ''
  document.title = '200 Years Ago — ' + $('#date').textContent
  if (!articles.length) {
    main.replaceChildren(el('p', 'message', date ?
      'No papers indexed for this date. A new edition is due at midnight in Auckland.' :
      'There was no 29 February two centuries ago. We return tomorrow.'))
    return
  }
  const items = articles.map(item => ({...item, day: date}))
  const front = el('section', 'front')
  front.append(clipping(items[0], true))
  for (const start of [1, 2]) {
    const side = el('div', start === 1 ? 'left' : 'right')
    for (let i = start; i < Math.min(5, items.length); i += 2) side.append(clipping(items[i]))
    if (side.childNodes.length) front.append(side)
  }
  main.replaceChildren(front)
  if (items.length > 5) {
    const extra = el('section', 'extra')
    extra.append(...items.slice(5).map(item => clipping(item)))
    main.append(el('h2', 'more', 'Further Dispatches'), extra)
  }
  updateMarks()
}

async function loadEdition() {
  clearTimeout(refreshTimer)
  deadline = Infinity
  try {
    const response = await fetch('/api/today', {signal: AbortSignal.timeout(15000)})
    if (!response.ok) throw Error(response.statusText)
    const edition = await response.json()
    publish(edition)
    deadline = Date.now() + edition.refreshIn * 1000
    refreshTimer = setTimeout(loadEdition, edition.refreshIn * 1000)
  } catch {
    const message = el('p', 'message', 'Today’s edition could not be delivered. ')
    message.append(button('Try again', loadEdition))
    main.replaceChildren(message)
    refreshTimer = setTimeout(loadEdition, 60000)
  }
}

function loadSaved() {
  try {
    saved = JSON.parse(localStorage.getItem(storageKey) || '[]')
    if (!Array.isArray(saved)) saved = []
  } catch {
    saved = []
  }
  updateMarks()
}

$('#about').onclick = $('#sources').onclick = () => show($('#notes').content.cloneNode(true))
$('#saved').onclick = showSaved
$('#printEdition').onclick = () => window.print()
dialog.onclick = event => {
  if (event.target === dialog) {
    const box = dialog.getBoundingClientRect()
    if (event.clientX < box.left || event.clientX > box.right ||
        event.clientY < box.top || event.clientY > box.bottom) dialog.close()
  }
}
document.addEventListener('visibilitychange', () => {
  if (!document.hidden && Date.now() >= deadline) loadEdition()
})
window.addEventListener('storage', loadSaved)
loadSaved()
loadEdition()
