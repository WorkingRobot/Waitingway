const DAY = 24 * 60 * 60 * 1000;

const status_lookup = {
    1: ['Online', 'status-online'],
    2: ['Issues', 'status-issues'],
    3: ['Offline', 'status-offline'],
    null: ['Status Unknown', 'status-unknown']
};
const create_lookup = {
    true: ['Character Creation Available', 'status-create'],
    false: ['Character Creation Unavailable', 'status-congested'],
    null: ['Character Creation Unknown', 'create-unknown']
};
const transfer_lookup = {
    false: ['DC Travel Allowed', 'status-transferrable'],
    true: ['DC Travel Prohibited', 'status-prohibited'],
    null: ['DC Travel Unknown', 'travel-unknown']
};

let summary;

function icon([tooltip, class_name], placement) {
    let span = el('span', class_name, el('span', 'status'));
    span.dataset.tooltip = tooltip;
    span.dataset.placement = placement;
    return span;
}

function queue_line(world) {
    let age = Date.now() - Date.parse(world.queue_last_update);
    if (!world.queue_last_update || age >= DAY) {
        let last = world.queue_last_update ? `Last login ${brief(age, { largest: 1 })} ago` : 'No logins yet';
        return el('div', 'wait', el('b', '', '–'), el('small', '', last));
    }
    let line = el('div', 'wait', el('b', '', say(world.queue_duration)));
    if (world.queue_size) {
        line.append(el('small', '', `${world.queue_size} in queue`));
    }
    line.dataset.tooltip = `Queue time updated ${brief(age)} ago`;
    return line;
}

function card(world) {
    let icons = el(
        'div',
        'world-icons',
        icon(status_lookup[world.world_status], 'shifted'),
        icon(create_lookup[world.world_character_creation_enabled], 'shifted-long'),
        icon(transfer_lookup[world.travel_prohibited], 'shifted-long')
    );
    let header = el('header', '', el('h4', '', world.name), icons);
    return el('div', 'shadow-container', el('article', 'world', header, queue_line(world)));
}

function section(datacenter) {
    let worlds = summary.worlds.filter((w) => w.datacenter_id === datacenter.id).sort((a, b) => a.id - b.id);
    return el(
        'section',
        'duty-section',
        el('hgroup', '', el('h2', '', datacenter.name)),
        el('div', 'cards', ...worlds.map(card))
    );
}

function draw() {
    document.title = `${region.name} Worlds - Waitingway`;
    $('#travel').textContent = say(summary.average_travel_time);

    let datacenters = summary.datacenters.filter((d) => d.region_id === region.id).sort((a, b) => a.id - b.id);
    let box = $('#worlds');
    let next = el('div', '', ...datacenters.map(section));
    let old_cards = box.querySelectorAll('.shadow-container');
    let new_cards = next.querySelectorAll('.shadow-container');
    let same_worlds = box.dataset.region === region.abbreviation && old_cards.length === new_cards.length;
    if (same_worlds) {
        old_cards.forEach((old, i) => old.isEqualNode(new_cards[i]) || old.replaceWith(new_cards[i]));
    } else {
        box.replaceChildren(...next.children);
        box.dataset.region = region.abbreviation;
    }
}

function update(data) {
    summary = data;
    if (region) {
        draw();
    } else {
        setup_regions(summary.regions, draw);
        set_loading(false);
    }
}

const saved_summary = saved('summary');
if (saved_summary) {
    update(saved_summary);
}
poll('/api/v1/summary', 15000, (data) => {
    store.set('summary', JSON.stringify(data));
    update(data);
});

$('.theme-toggle').onclick = (e) => {
    e.preventDefault();
    toggleTheme();
};
