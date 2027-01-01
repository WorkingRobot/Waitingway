const $ = (selector) => document.querySelector(selector);
const store = {
    get(key) {
        try {
            return localStorage.getItem(key);
        } catch {
            return null;
        }
    },
    set(key, value) {
        try {
            localStorage.setItem(key, value);
        } catch {}
    }
};

function el(tag, class_name, ...children) {
    let element = document.createElement(tag);
    if (class_name) {
        element.className = class_name;
    }
    element.append(...children.filter((child) => child != null));
    return element;
}

function image(src, class_name = '', alt = '') {
    let img = el('img', class_name);
    img.src = src;
    img.alt = alt;
    img.loading = 'lazy';
    return img;
}

function link(text, href, class_name) {
    let a = el('a', class_name, text);
    a.href = href;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    return a;
}

const brief = humanizeDuration.humanizer({
    language: 'short',
    languages: { short: { d: () => 'd', h: () => 'h', m: () => 'm', s: () => 's' } },
    spacer: '',
    delimiter: ' ',
    units: ['d', 'h', 'm', 's'],
    largest: 2,
    round: true
});
function say(seconds) {
    return seconds < 1 ? 'Instant' : brief(seconds * 1000);
}

function saved(key) {
    try {
        return JSON.parse(store.get(key));
    } catch {
        return null;
    }
}

function nearest_region() {
    let zone = Intl.DateTimeFormat().resolvedOptions().timeZone || '';
    let [area, city] = zone.split('/');
    if (area === 'Asia') {
        let cities = { Seoul: 'KR', Taipei: 'TW', Shanghai: 'CN', Urumqi: 'CN', Hong_Kong: 'CN', Macau: 'CN' };
        return cities[city] || 'JP';
    }
    let pacific = city === 'Honolulu' ? 'NA' : 'OC';
    return { Europe: 'EU', Africa: 'EU', Australia: 'OC', Pacific: pacific }[area] || 'NA';
}

let region;
function setup_regions(regions, on_pick) {
    regions = regions.toSorted((a, b) => a.id - b.id);
    let menu = $('#region-menu');
    let find = (name) => regions.find((r) => r.abbreviation === name);
    let links = [];

    function pick(next) {
        region = next;
        for (let a of links) {
            if (a.dataset.region === region.abbreviation) {
                a.setAttribute('aria-current', 'true');
            } else {
                a.removeAttribute('aria-current');
            }
        }
        menu.querySelector('summary').textContent = region.name;
        on_pick();
    }

    for (let r of regions) {
        for (let list of ['#region-tabs', '#region-menu ul']) {
            let a = el('a', '', r.name);
            a.href = `?region=${r.abbreviation}`;
            a.dataset.region = r.abbreviation;
            a.onclick = (e) => {
                if (e.ctrlKey || e.metaKey || e.shiftKey) {
                    return;
                }
                e.preventDefault();
                menu.open = false;
                history.replaceState(null, '', a.href);
                store.set('region', r.abbreviation);
                pick(r);
            };
            links.push(a);
            $(list).append(el('li', '', a));
        }
    }

    let asked = find(new URLSearchParams(location.search).get('region'));
    if (asked) {
        store.set('region', asked.abbreviation);
    }
    pick(asked || find(store.get('region')) || find(nearest_region()) || regions[0]);
}

function set_loading(loading) {
    $('.loading').hidden = !loading;
    $('main').hidden = loading;
}

function close_on_outside_click(menu) {
    document.addEventListener('click', (e) => {
        if (!menu.contains(e.target)) {
            menu.open = false;
        }
    });
}
close_on_outside_click($('#region-menu'));

function updateAnchorOffset() {
    document.documentElement.style.setProperty('--link-offset', `${$('.bar').offsetHeight}px`);
}
addEventListener('resize', updateAnchorOffset);
updateAnchorOffset();

const timer_link = $('.timer-container');
const timer_group = timer_link.querySelector('.timer');
const timer_circle = timer_group.querySelector('circle');
let timer;
let poll_id = 0;

async function poll(url, interval, update) {
    let id = ++poll_id;
    clearInterval(timer);
    timer_circle.removeAttribute('stroke-dashoffset');
    timer_link.dataset.tooltip = 'Reloading';
    timer_group.classList.replace('timer-waiting', 'timer-reloading');

    try {
        let response = await fetch(url);
        if (!response.ok) {
            throw new Error(`${url} returned ${response.status}`);
        }
        let data = await response.json();
        if (id === poll_id) {
            update(data);
        }
    } catch (e) {
        console.error(e);
    }
    if (id !== poll_id) {
        return;
    }

    timer_group.classList.replace('timer-reloading', 'timer-waiting');
    let start = Date.now();
    timer = setInterval(() => {
        // Don't update in the background
        if (document.visibilityState === 'hidden') {
            return;
        }
        let elapsed = Date.now() - start;
        if (elapsed >= interval) {
            poll(url, interval, update);
            return;
        }
        timer_circle.setAttribute('stroke-dashoffset', (-9 * 2 * Math.PI * elapsed) / interval);
        let left = interval - elapsed;
        timer_link.dataset.tooltip = `Reloading ${left < 500 ? 'soon' : `in ${brief(left)}`}`;
    }, 100);
}

const MODAL_ANIMATION = 400;
let visibleModal = null;

function toggleModal(e) {
    e.preventDefault();
    let modal = document.getElementById(e.currentTarget.dataset.target);
    if (modal.open) {
        closeModal(modal);
    } else {
        openModal(modal);
    }
}

function openModal(modal) {
    let html = document.documentElement;
    let scrollbarWidth = window.innerWidth - html.clientWidth;
    if (scrollbarWidth) {
        html.style.setProperty('--pico-scrollbar-width', `${scrollbarWidth}px`);
    }
    html.classList.add('modal-is-open', 'modal-is-opening');
    setTimeout(() => {
        visibleModal = modal;
        html.classList.remove('modal-is-opening');
    }, MODAL_ANIMATION);
    modal.showModal();
}

function closeModal(modal) {
    visibleModal = null;
    let html = document.documentElement;
    html.classList.add('modal-is-closing');
    setTimeout(() => {
        html.classList.remove('modal-is-closing', 'modal-is-open');
        html.style.removeProperty('--pico-scrollbar-width');
        modal.close();
    }, MODAL_ANIMATION);
}

document.addEventListener('click', (e) => {
    if (visibleModal && !e.composedPath().includes(visibleModal.querySelector('article'))) {
        closeModal(visibleModal);
    }
});

document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && visibleModal) {
        closeModal(visibleModal);
    }
});
