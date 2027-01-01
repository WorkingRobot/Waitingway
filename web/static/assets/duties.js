const role_lookup = { null: 'any', 1: 'tank', 2: 'healer', 3: 'dps' };
const role_info = { tank: ['Tank', 62581], healer: ['Healer', 62582], dps: ['DPS', 62583], any: ['Any role'] };
const THREE = ['tank', 'healer', 'dps'];
const position_lookup = { 1: '1st', 2: '2nd\u20135th', 6: '6th\u201310th', 11: '11th\u201320th', 21: '21st\u201340th', 41: 'After 40th' };
const estimate_lookup = { 1: '1m', 2: '2\u20133m', 4: '4\u20135m', 6: '6\u20137m', 8: '8\u201310m', 11: '11\u201315m', 16: '16\u201330m' };
const WEEK = 7 * 24 * 60 * 60 * 1000;
const wiki_lookup = {
    'Crystalline Conflict (Casual Match)': 'Crystalline Conflict',
    'Crystalline Conflict (Ranked Match)': 'Crystalline Conflict',
    "Alzadaal's Legacy": "Alzadaal's Legacy (Duty)",
    'The Fell Court of Troia': 'The Fell Court of Troia (Duty)',
    'Ala Mhigo': 'Ala Mhigo (Duty)',
    'A Relic Reborn: the Chimera': 'A Relic Reborn: The Chimera'
};

const region_data = new Map();
let data;
let duty_type = '';
let show_all = false;
let best_role = 'dps';
let everyone = true;
let tab = store.get('duty-tab') || 'Wait times';
let open_queue = null;

function sum(values) {
    return values.reduce((a, b) => a + b, 0);
}

function count(values) {
    return values.filter((v) => v != null).length;
}

function css(name) {
    return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

function role_color(role) {
    return css(`--${role}`);
}

function expansion_color(id) {
    return css(`--s${id}`) || css('--rest');
}

function icon(id, hr = true) {
    let file = String(id).padStart(6, '0');
    return `https://v2.xivapi.com/api/asset?path=ui/icon/${file.slice(0, 3)}000/${file}${hr ? '_hr1' : ''}.tex&format=webp`;
}
function role_icon(role) {
    return role_info[role][1] ? image(icon(role_info[role][1])) : null;
}

function clock(hour) {
    return `${hour % 12 || 12} ${hour < 12 ? 'AM' : 'PM'}`;
}

function this_hour() {
    return new Date().getHours();
}

function hour_title(hour) {
    return `${clock(hour)}${hour === this_hour() ? ' (now)' : ''}`;
}

function to_local(utc_hours) {
    let offset = -Math.round(new Date().getTimezoneOffset() / 60);
    return utc_hours.map((_, hour) => utc_hours[(hour - offset + 48) % 24]);
}

function every_third(_, hour) {
    return hour % (innerWidth < 700 ? 6 : 3) ? '' : clock(hour);
}

function short_date(time) {
    return new Date(time).toLocaleDateString('en-US', { timeZone: 'UTC', month: 'short', day: 'numeric' });
}

function ago(time) {
    let minutes = (Date.now() - Date.parse(time)) / 6e4;
    if (minutes < 90) {
        return 'under 1h ago';
    }
    return minutes < 2880 ? `${Math.round(minutes / 60)}h ago` : `${Math.round(minutes / 1440)}d ago`;
}

function percent(value) {
    return value < 1 ? 'under 1%' : `${Math.round(value)}%`;
}

function exact_percent(value) {
    if (value < 1) {
        return 'under 1%';
    }
    return `${value < 10 ? Number(value.toFixed(1)) : Math.round(value)}%`;
}

function quickest_hour(hours) {
    return hours.reduce(
        (best, h, i) => (h?.wait != null && h.pops >= 10 && (best < 0 || h.wait < hours[best].wait) ? i : best),
        -1
    );
}

function short_name(queue) {
    let [kind, name] = queue.name.split(': ');
    if (queue.is_duty || !name) {
        return queue.name;
    }
    return kind === queue.type.name ? name : `${name} (${kind})`;
}

function prepare(response) {
    let shapes = Object.fromEntries(response.trends.wait_shapes.map((s) => [role_lookup[s.role], s.hours]));
    for (let queue of response.queues) {
        queue.is_duty = queue.content_id != null;
        queue.full_name = queue.name;
        queue.name = short_name(queue);
        queue.key = queue.is_duty ? `c${queue.content_id}` : `r${queue.roulette_id}`;
        queue.by_role = Object.fromEntries(queue.roles.map((r) => [role_lookup[r.role], r]));
        for (let [role, stats] of Object.entries(queue.by_role)) {
            stats.shape = (queue.is_duty && shapes[role]) || null;
        }
        let with_wait = THREE.filter((role) => queue.by_role[role]?.wait != null);
        let any = queue.by_role.any?.wait != null ? ['any'] : [];
        queue.shown = queue.pvp || !with_wait.length ? any : with_wait;
        queue.players = queue.by_role.any?.players ?? 0;
        queue.rare = !queue.shown.length && queue.by_role.any?.queues >= 20 && !queue.by_role.any.pops;
    }
    return response;
}

function is_roulette(queue) {
    return !queue.is_duty && !queue.pvp && queue.type?.name === 'Duty Roulette';
}

function is_pvp(queue) {
    return queue.pvp && (!queue.is_duty || queue.shown.length > 0);
}

function is_listed(queue) {
    return queue.is_duty && !queue.pvp;
}

function wait_at_hour(stats, hour, field) {
    let at = stats.hours[hour];
    let weight = at?.wait != null ? at.pops / (at.pops + 15) : 0;
    let usual = Math.log(stats[field] + 5) + (stats.shape?.[hour] ?? 0);
    let log = (weight && weight * Math.log(at[field] + 5)) + (1 - weight) * usual;
    return Math.max(0, Math.exp(log) - 5);
}

function wait_now(stats) {
    let now = new Date();
    let time = now.getUTCHours() + now.getUTCMinutes() / 60 - 0.5;
    let hour = Math.floor(time);
    let part = time - hour;
    let at = (field) =>
        wait_at_hour(stats, (hour + 24) % 24, field) * (1 - part) + wait_at_hour(stats, (hour + 1) % 24, field) * part;
    let wait = at('wait');
    return { wait, slow: Math.max(wait, at('slow_wait')), no_pops: stats.hours[now.getUTCHours()]?.pops === 0 };
}

Object.assign(Chart.defaults, { maintainAspectRatio: false });
Chart.defaults.font.family = getComputedStyle(document.body).fontFamily;
Chart.defaults.animation.duration = 250;
Chart.defaults.plugins.legend.display = false;
Object.assign(Chart.defaults.plugins.tooltip, { enabled: false, external: show_tooltip });

function show_tooltip({ chart, tooltip }) {
    let box = chart.canvas.parentNode;
    let tip = box.querySelector('.tip') || box.appendChild(el('div', 'tip'));
    tip.hidden = !tooltip.opacity;
    if (tip.hidden) {
        return;
    }

    let dot = null;
    if (chart.config.type === 'pie') {
        dot = el('i');
        dot.style.background = tooltip.labelColors[0].backgroundColor;
    }
    let titles = tooltip.title.filter(Boolean).map((title) => el('strong', '', title));
    let rows = tooltip.body
        .flatMap((b) => b.lines)
        .map((line) => {
            let [name, value] = line.split(': ');
            return el('div', '', el('span', '', dot, name), value ? el('b', '', value) : null);
        });
    tip.replaceChildren(...titles, ...rows);

    let half = tip.offsetWidth / 2;
    let left = Math.max(half, Math.min(box.clientWidth - half, tooltip.caretX));
    let arrow = Math.max(10, Math.min(2 * half - 10, tooltip.caretX - left + half));
    tip.style.setProperty('--arrow', `${arrow}px`);
    tip.style.left = `${left}px`;
    tip.style.top = `${tooltip.caretY}px`;
}

function chart(label, height, config) {
    let canvas = el('canvas');
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', label);
    let box = el('div', 'chart', canvas);
    box.style.height = `${height}px`;
    queueMicrotask(() => {
        if (box.isConnected) {
            new Chart(canvas, config);
        }
    });
    return box;
}

function axes(format_tick, step_size) {
    let color = css('--pico-muted-color');
    return {
        x: {
            grid: { display: false },
            border: { display: false },
            ticks: { color, autoSkip: false, maxRotation: 0, callback: every_third }
        },
        y: {
            beginAtZero: true,
            border: { display: false },
            grid: { color: css('--pico-muted-border-color') },
            ticks: { color, stepSize: step_size, callback: format_tick }
        }
    };
}

function time_axes(max) {
    let steps = [5, 10, 15, 30, 60, 120, 180, 300, 600, 900, 1800, 3600];
    let format = (v) => {
        if (!v) {
            return '0';
        }
        return v < 60 ? `${v}s` : `${Number((v / 60).toFixed(1))}m`;
    };
    return axes(format, steps.find((step) => max / step <= 4) || 3600);
}

const by_column = { mode: 'index', intersect: false };
function shade(highlight) {
    return highlight
        ? css('--pico-primary')
        : `color-mix(in srgb, ${css('--pico-primary')} 45%, ${css('--pico-card-background-color')})`;
}

function hour_bars(label, values, tooltip, scales, height = 220) {
    return chart(label, height, {
        type: 'bar',
        data: {
            labels: values.map((_, hour) => hour_title(hour)),
            datasets: [
                {
                    data: values.map((v) => v ?? null),
                    backgroundColor: values.map((_, hour) => shade(hour === this_hour())),
                    borderRadius: 3,
                    categoryPercentage: 0.9,
                    barPercentage: 0.9,
                    minBarLength: 2
                }
            ]
        },
        options: {
            scales,
            interaction: by_column,
            plugins: { tooltip: { callbacks: { label: (c) => tooltip(c.dataIndex) } } }
        }
    });
}

function spread_chart(spreads) {
    let max = Math.max(...spreads.flatMap((s) => s || [0]));
    let tooltip = (c) => {
        let spread = spreads[c.dataIndex];
        if (!spread) {
            return 'Not enough queues';
        }
        return [`Fast: ${say(spread[1])}`, `Usual: ${say(spread[9])}`, `Slow: ${say(spread[17])}`];
    };
    return chart('Range of waits by time of day', 260, {
        type: 'violin',
        data: {
            labels: spreads.map((_, hour) => hour_title(hour)),
            datasets: [
                {
                    data: spreads.map((s) => s || []),
                    backgroundColor: spreads.map((_, hour) => shade(hour === this_hour())),
                    borderWidth: 0,
                    itemRadius: 0,
                    outlierRadius: 0,
                    medianRadius: 0,
                    meanRadius: 0,
                    categoryPercentage: 1,
                    barPercentage: 0.95
                }
            ]
        },
        options: {
            scales: time_axes(max),
            interaction: by_column,
            plugins: { tooltip: { callbacks: { label: tooltip } } }
        }
    });
}

const patch_lines = {
    id: 'patch_lines',
    afterDatasetsDraw({ ctx, chartArea, scales: { x } }) {
        let step = x.getPixelForValue(1) - x.getPixelForValue(0);
        ctx.save();
        ctx.strokeStyle = ctx.fillStyle = css('--pico-color');
        ctx.setLineDash([4, 4]);
        ctx.font = `12px ${Chart.defaults.font.family}`;
        ctx.textAlign = 'center';
        for (let patch of data.patches) {
            let weeks = (Date.parse(patch.date) - Date.parse(data.first_week)) / WEEK;
            let at = x.getPixelForValue(0) + (weeks - 0.5) * step;
            if (at < chartArea.left || at > chartArea.right) {
                continue;
            }
            ctx.beginPath();
            ctx.moveTo(at, chartArea.top);
            ctx.lineTo(at, chartArea.bottom);
            ctx.stroke();
            ctx.fillText(patch.name, at, chartArea.top - 6);
        }
        ctx.restore();
    }
};

function week_chart(weeks) {
    let start = Date.parse(data.first_week);
    let week_date = (i) => short_date(start + i * WEEK);
    let scales = time_axes(Math.max(...weeks));
    scales.x.ticks.callback = (_, i) => (i % 2 ? '' : week_date(i));
    let tooltip = (c) => [
        `Usual wait: ${say(c.raw)}`,
        ...data.patches
            .filter((p) => Math.floor((Date.parse(p.date) - start) / WEEK) === c.dataIndex)
            .map((p) => `Patch ${p.name}: ${short_date(p.date)}`)
    ];
    return chart('Wait by week', 190, {
        type: 'bar',
        data: {
            labels: weeks.map((_, i) => `${week_date(i)} \u2013 ${week_date(i + 6 / 7)}`),
            datasets: [{ data: weeks, backgroundColor: shade(false), borderRadius: 3, minBarLength: 2 }]
        },
        plugins: [patch_lines],
        options: {
            layout: { padding: { top: 18 } },
            scales,
            interaction: by_column,
            plugins: { tooltip: { callbacks: { label: tooltip } } }
        }
    });
}

function pie(label, parts, background = '--pico-card-background-color') {
    parts = parts.filter((p) => p.value !== 0);
    let text = (p) => (p.value == null ? 'under 5%' : percent(p.value));
    let key = el('ul');
    for (let part of parts) {
        let color = el('i');
        color.style.background = part.color;
        key.append(el('li', '', color, el('span', '', part.name), el('b', '', text(part))));
    }
    let shown = parts.filter((p) => p.value);
    let description = `${label}: ${parts.map((p) => `${p.name} ${text(p)}`).join(', ')}`;
    let canvas = chart(description, 150, {
        type: 'pie',
        data: {
            labels: shown.map((p) => p.name),
            datasets: [
                {
                    data: shown.map((p) => p.value),
                    backgroundColor: shown.map((p) => p.color),
                    borderColor: css(background),
                    borderWidth: 2
                }
            ]
        },
        options: {
            plugins: {
                tooltip: { callbacks: { title: () => '', label: (c) => `${c.label}: ${percent(c.raw)}` } }
            }
        }
    });
    return el('div', 'pie', canvas, key);
}

function queue_name(name) {
    let parts = name.split(/(\([^()]+\))/);
    return el('span', '', ...parts.map((part) => (part.startsWith('(') ? el('span', 'paren', part) : part)));
}

function bars(rows, max = Math.max(...rows.map((r) => r.value), 0.001)) {
    let list = el('ol', 'bars');
    for (let row of rows) {
        let bar = el('i');
        bar.style.width = `${(row.value / max) * 100}%`;
        if (row.color) {
            bar.style.background = row.color;
        }
        let name = el(
            'span',
            'n',
            row.icon ? image(row.icon) : null,
            queue_name(row.name),
            row.tag ? el('small', '', row.tag) : null
        );
        list.append(el('li', '', name, el('span', 'track', bar), el('span', 'p', row.text ?? percent(row.value))));
    }
    return list;
}

function wait_bars(rows) {
    return bars(rows.map(([name, value]) => ({ name, value, text: say(value) })));
}

function block(title, subtitle, body, class_name = '') {
    let heading = el('h5', '', title);
    return el('section', `block ${class_name}`.trim(), heading, subtitle ? el('p', 'sub', subtitle) : null, body);
}

function button_group(options, value, pick) {
    let group = el('div', 'group');
    group.setAttribute('role', 'group');
    for (let [name, option] of options) {
        let button = el('button', option === value ? '' : 'outline secondary', name);
        button.type = 'button';
        button.setAttribute('aria-pressed', option === value);
        button.onclick = () => pick(option);
        group.append(button);
    }
    return group;
}

function missing() {
    let dalamud = link('Dalamud', 'https://goatcorp.github.io');
    return el('p', 'empty', 'Not enough queues yet. Install the Waitingway ', dalamud, ' plugin to help contribute!');
}

function no_wait(queue) {
    return queue.rare ? 'Rarely pops' : 'Not enough queues yet';
}

function wait_line(stats, role, label) {
    let line = el('div', 'wait', role_icon(role), label ? el('span', 'role', role_info[role][0]) : null);
    line.dataset.role = role;
    let set_tooltip = (text) => {
        if (!label) {
            line.dataset.tooltip = text;
        }
        return line;
    };

    if (stats?.wait == null) {
        line.classList.add('none');
        line.append(el('b', '', '\u2013'));
        return set_tooltip('Not enough queues yet');
    }

    let { wait, slow, no_pops } = wait_now(stats);
    if (no_pops) {
        line.append(el('b', '', label ? '\u2013' : 'No pops'));
        if (!label) {
            line.append(el('small', '', 'at this hour'));
        }
        return set_tooltip(`Usually: ${say(stats.wait)}`);
    }
    line.append(el('b', '', say(wait)));
    if (say(slow) !== say(wait)) {
        line.append(el('small', '', el('span', 'up', 'up '), `to ${say(slow)}`));
    }
    return set_tooltip(`Now: ${say(wait)}\nUsually: ${say(stats.wait)}`);
}

function type_icon(type) {
    let span = el('span', 'type', image(icon(type.icon), '', type.name));
    span.dataset.tooltip = type.name;
    span.dataset.placement = 'left';
    return span;
}

function card(queue) {
    let waits = el('div', 'waits');
    if (!queue.shown.length) {
        waits.append(el('p', 'last', no_wait(queue)));
    } else if (queue.shown[0] === 'any') {
        waits.append(wait_line(queue.by_role.any, 'any'));
        let last = queue.by_role.any.last_pop;
        if (queue.pvp && last) {
            waits.append(el('p', 'last', `Last pop ${ago(last)}`));
        }
    } else {
        waits.append(...THREE.map((role) => wait_line(queue.by_role[role], role)));
    }

    let title = el('h4', '', el('button', '', queue_name(queue.name)), is_listed(queue) ? type_icon(queue.type) : null);
    let article = el(
        'article',
        'duty',
        image(icon(queue.image, false), 'banner'),
        queue.level ? el('small', 'tag', `Lv. ${queue.level}`) : null,
        el('div', 'in', title, waits)
    );
    article.onclick = (e) => open_duty(queue, e.target.closest('.wait')?.dataset.role);
    return el('div', 'shadow-container', article);
}

function stat_list(queue, role) {
    let stats = queue.by_role[role];
    let { wait, slow, no_pops } = wait_now(stats);
    let list = el('dl', 'stats');
    let add = (name, value, detail) =>
        list.append(el('div', '', el('dt', '', name), el('dd', '', value, detail ? el('small', '', detail) : null)));

    let any = role === 'any';
    let name = role_info[role][0];
    if (any) {
        let detail = !no_pops && say(slow) !== say(wait) && `up to ${say(slow)}`;
        add('Wait right now', no_pops ? 'No pops' : say(wait), detail);
    }
    add(any ? 'Usual wait' : `Usual ${name} wait`, say(stats.wait));

    let hours = to_local(stats.hours);
    let best = quickest_hour(hours);
    if (has_hours(stats) && best >= 0 && hours[best].wait < stats.wait * 0.75) {
        add(any ? 'Best time' : `Best time for ${name}`, clock(best), say(hours[best].wait));
    }
    if (queue.pvp && stats.last_pop) {
        add('Last pop', ago(stats.last_pop));
    }
    return list;
}

function has_hours(stats) {
    return count(stats.hours.map((h) => h?.wait)) >= 6;
}

function hour_waits(stats) {
    let hours = to_local(stats.hours);
    let spreads = stats.spreads.some(Boolean) && to_local(stats.spreads);
    let body = el('div');
    let tooltip = (hour) => {
        let at = hours[hour];
        if (at?.wait != null) {
            return [`Usual wait: ${say(at.wait)}`, `Up to: ${say(at.slow_wait)}`];
        }
        return at?.pops === 0 ? 'No pops' : 'Not enough queues';
    };
    let draw = (full) => {
        let waits = hours.map((h) => h?.wait);
        let max = Math.max(...waits.map((w) => w ?? 0));
        body.replaceChildren(full ? spread_chart(spreads) : hour_bars('Wait by hour', waits, tooltip, time_axes(max)));
        if (spreads) {
            let options = [
                ['Usual wait', false],
                ['All waits', true]
            ];
            body.append(el('div', 'under', button_group(options, full, draw)));
        }
    };
    draw(false);
    return block('Wait by hour', '', body, 'wide');
}

function wait_tab(queue, role) {
    let stats = queue.by_role[role];
    let blocks = [];
    let both = (pair) => pair.yes != null && pair.no != null;

    if (count(stats.weeks) >= 4) {
        blocks.push(block('Wait by week', '', week_chart(stats.weeks)));
    }
    if (both(stats.join_wait)) {
        let rows = [
            ['On', stats.join_wait.yes],
            ['Off', stats.join_wait.no]
        ];
        blocks.push(block('Wait with Join Party in Progress', '', wait_bars(rows)));
    }
    let queues = (stats.party.yes ?? 0) + (stats.party.no ?? 0);
    if (both(stats.party) && queues >= 50) {
        let solo = (100 * stats.party.no) / queues;
        let parts = [
            { name: 'Solo', value: solo, color: css('--s0') },
            { name: 'Party', value: 100 - solo, color: css('--s1') }
        ];
        blocks.push(block('How people queue', '', pie('How people queue', parts)));
    }
    if (both(stats.party_wait)) {
        let rows = [
            ['Solo', stats.party_wait.no],
            ['Party', stats.party_wait.yes]
        ];
        blocks.push(block('Solo vs. party wait', '', wait_bars(rows)));
    }
    if (both(stats.language_wait)) {
        let rows = [
            ['All 4', stats.language_wait.yes],
            ['Only 1', stats.language_wait.no]
        ];
        blocks.push(block('Wait by languages picked', '', wait_bars(rows)));
    }
    if (blocks.length % 2) {
        blocks.at(-1).classList.add('wide');
    }
    return has_hours(stats) ? [hour_waits(stats), ...blocks] : blocks;
}

function queue_ends(stats) {
    if (stats.queues < 100 || stats.pops == null) {
        return null;
    }
    let left = stats.queues - stats.pops;
    let share = (n) => (n >= 5 ? Math.round((100 * n) / stats.queues) : null);
    let [repopped, gone] = [share(stats.repopped), share(left)];
    let parts = [
        { name: 'Entered on first pop', value: 100 - (repopped ?? 0) - (gone ?? 0), color: css('--s0') },
        { name: 'Needed another pop', value: repopped, color: css('--s3') },
        { name: 'Left the queue', value: gone, color: css('--rest') }
    ];
    return block('How queues end', '', pie('How queues end', parts));
}

function line_tab(queue, role) {
    let stats = queue.by_role[role];
    let name = role_info[role][0];
    let blocks = [];
    if (count(stats.positions) >= 6) {
        let positions = to_local(stats.positions);
        let tooltip = (hour) =>
            positions[hour] != null ? `Players: ${Math.round(positions[hour])}` : 'Not enough queues';
        let body = hour_bars(
            'Players in queue by hour',
            positions,
            tooltip,
            axes((v) => v),
            190
        );
        blocks.push(block(`${role === 'dps' ? name : `${name}s`} in queue`, '', body, 'wide'));
    }
    let add = (title, buckets, label) => {
        if (buckets.length < 2) {
            return;
        }
        blocks.push(block(title, '', wait_bars(buckets.map((b) => [label(b.from), b.wait]))));
    };
    add('Wait by queue position', stats.by_position, (from) => position_lookup[from]);
    add('Game estimate vs. actual wait', stats.by_estimate, (from) => `Says ${estimate_lookup[from]}`);
    add('Remaining wait', stats.remaining, (from) => `After ${from}m`);
    let ends = role !== 'any' && queue_ends(stats);
    if (ends) {
        blocks.push(ends);
    }
    return blocks;
}

function roles_in_queue(queue) {
    let times = THREE.map((role) => queue.by_role[role]?.time_in_queue);
    if (queue.pvp || count(times) < 3) {
        return null;
    }
    return THREE.map((role, i) => ({
        name: role_info[role][0],
        value: (100 * times[i]) / sum(times),
        color: role_color(role)
    }));
}

function among_text(rest) {
    let word = el('span', 'sus', 'Among');
    word.onpointerenter = () => word.replaceWith(image('/assets/among.png', 'among', 'Among'));
    return el('span', '', word, rest);
}

function join_rate(joins) {
    return (100 * joins.in_progress) / joins.pops;
}

function join_enabled(joins) {
    return Math.round((100 * joins.enabled) / joins.queues);
}

function join_block(joins, class_name) {
    let rate = join_rate(joins);
    let shown = rate < 1 ? rate : Math.round(rate);
    let parts = [
        { name: 'In progress', value: shown, color: css('--s1') },
        { name: 'New run', value: 100 - Math.max(1, shown), color: css('--s0') }
    ];
    let text = among_text(` the ${join_enabled(joins)}% with Join Party in Progress on, last 6 months`);
    return block('Joined in progress', text, pie('Joined in progress', parts), class_name);
}

function duty_blocks(queue, redraw) {
    let split = everyone || !queue.duties_at_cap ? queue.duties : queue.duties_at_cap;
    let blocks = [];
    if (queue.duties_at_cap) {
        let options = [
            ['All players', true],
            [`Level ${data.level_cap} players`, false]
        ];
        let pick = (value) => {
            everyone = value;
            redraw();
        };
        blocks.push(el('div', 'under wide', button_group(options, everyone, pick)));
    }

    let share = (n) => (100 * n) / split.queues;
    let has_expansions = split.expansions.length > 1;
    if (has_expansions) {
        let parts = split.expansions.map((e) => ({
            name: e.name,
            value: share(e.queues),
            color: expansion_color(e.id)
        }));
        blocks.push(block('Expansions', '', pie('Expansions', parts), 'tall'));
    }

    let body = el('div');
    if (split.duties.length) {
        let rows = split.duties.map((d) => ({
            name: d.name,
            tag: d.level ? `Lv. ${d.level}` : null,
            value: share(d.queues),
            text: exact_percent(share(d.queues))
        }));
        body.append(bars(rows.slice(0, 10), rows[0].value));
        if (rows.length > 10) {
            let more = el('button', 'more outline secondary', `Show all ${rows.length}`);
            more.onclick = () => body.replaceChildren(bars(rows, rows[0].value));
            body.append(more);
        }
    } else {
        body.append(el('p', 'sub', 'Not enough queues yet'));
    }
    blocks.push(block('Most common duties', '', body, has_expansions ? '' : 'wide'));
    blocks.push(el('p', 'foot wide', `Based on ${split.queues.toLocaleString()} queues, last 4 weeks`));
    return blocks;
}

function has_duties(queue) {
    return queue.duties && (queue.duties.duties.length || queue.duties.expansions.length > 1);
}

function shared_tab(queue) {
    let roles = roles_in_queue(queue);
    let blocks = [];
    if (roles) {
        blocks.push(block('Roles in queue', 'Estimated', pie('Roles in queue', roles), queue.joins ? '' : 'wide'));
    }
    if (queue.joins) {
        blocks.push(join_block(queue.joins, roles ? '' : 'wide'));
    }
    if (has_duties(queue)) {
        let box = el('div', 'blocks wide');
        let draw = () => box.replaceChildren(...duty_blocks(queue, redraw));
        let redraw = () => {
            draw();
            box.querySelector('[role=group] [aria-pressed=true]').focus();
        };
        draw();
        blocks.push(box);
    }
    return blocks;
}

function shared_name(queue) {
    let duties = has_duties(queue);
    if (roles_in_queue(queue)) {
        return duties ? 'Duties & roles' : 'Roles';
    }
    return duties ? 'Duties' : '';
}

function wiki_link(queue) {
    let name =
        wiki_lookup[queue.full_name] || queue.full_name.replaceAll('\u2013', '-').replace(/^The (Palace of the Dead)/, '$1');
    let query = new URLSearchParams({ search: name, go: 'Go' });
    let a = link('Wiki', `https://ffxiv.consolegameswiki.com/wiki/Special:Search?${query}`, 'wiki');
    a.setAttribute('aria-label', `${queue.name} on the wiki`);
    return a;
}

function duty_header(queue) {
    let close = el('button');
    close.setAttribute('rel', 'prev');
    close.setAttribute('aria-label', 'Close');
    close.dataset.target = 'modal-duty';
    close.onclick = toggleModal;
    let level = queue.level ? el('small', '', `Lv. ${queue.level}`) : null;
    let title = el('h3', '', type_icon(queue.type), el('span', '', queue_name(queue.name), level));
    return el('header', '', image(icon(queue.image), 'banner'), close, wiki_link(queue), title);
}

function open_duty(queue, role) {
    let modal = $('#modal-duty');
    let picker = el('div', 'pick');
    let lead = el('div');
    let tabs = el('div', 'tabs');
    let body = el('div', 'blocks');
    let foot = el('p', 'foot');
    tabs.setAttribute('role', 'tablist');

    let by_role = queue.shown.length > 0 && queue.shown[0] !== 'any';
    let shared = by_role && shared_name(queue);
    let current = queue.shown.includes(role) ? role : shared ? 'all' : queue.shown.at(-1);

    function draw_picker(latest) {
        if (!by_role) {
            return;
        }
        let choice = (key, ...children) => {
            let button = el('button', key === 'all' ? 'all' : '', ...children);
            button.setAttribute('aria-pressed', key === current);
            button.onclick = () => {
                current = key;
                redraw();
            };
            return button;
        };
        let choices = queue.shown.map((key) => choice(key, wait_line(latest.by_role[key], key, true)));
        if (shared) {
            let label = el('div', 'wait', el('span', 'role', 'All roles'), el('b', '', shared));
            choices.push(choice('all', label));
            picker.classList.add('four');
        }
        picker.replaceChildren(el('p', 'now', 'Wait right now'), ...choices);
    }

    function redraw() {
        draw_picker(queue);
        let stats = queue.by_role[current];
        let all = stats
            ? { 'Wait times': wait_tab(queue, current), Queue: line_tab(queue, current) }
            : { all: shared_tab(queue) };
        let names = Object.keys(all).filter((name) => all[name].length);
        let active = names.includes(tab) ? tab : names[0];

        lead.hidden = foot.hidden = !stats;
        if (stats) {
            lead.replaceChildren(stat_list(queue, current));
            let weeks = queue.is_duty ? 'last 8 weeks' : 'last 4 weeks';
            foot.textContent =
                stats.pops < 20
                    ? 'Rough estimate, not much data yet'
                    : `Based on ${stats.queues.toLocaleString()} solo queues, ${weeks}`;
        }
        tabs.hidden = names.length < 2;
        tabs.replaceChildren(
            ...names.map((name) => {
                let button = el('button', '', name);
                button.setAttribute('role', 'tab');
                button.setAttribute('aria-selected', name === active);
                button.onclick = () => {
                    tab = name;
                    store.set('duty-tab', name);
                    redraw();
                    tabs.querySelector('[aria-selected=true]').focus();
                };
                return button;
            })
        );
        body.replaceChildren(...(active ? all[active] : []));
    }

    modal.replaceChildren(el('article', '', duty_header(queue), picker, lead, tabs, body, foot));
    openModal(modal);
    modal.querySelector('[rel=prev]').blur();
    if (current) {
        redraw();
    } else {
        lead.append(el('p', 'empty', no_wait(queue)));
    }
    open_queue = { key: queue.key, region, draw_picker };
}

function type_label(type) {
    return el('span', 'type-name', type ? image(icon(type.icon)) : null, type?.name || 'All types');
}

function draw_type_menu() {
    let shown = data.queues.filter((q) => is_listed(q) && (q.shown.length || q.rare));
    let types = [...new Map(shown.map((q) => [q.type.name, q.type])).values()];
    if (!types.some((t) => t.name === duty_type)) {
        duty_type = '';
    }

    let menu = $('#type-menu');
    let summary = menu.querySelector('summary');
    summary.replaceChildren(type_label(types.find((t) => t.name === duty_type)));
    let option = (type) => {
        let input = el('input');
        input.type = 'radio';
        input.name = 'type';
        input.checked = (type?.name ?? '') === duty_type;
        input.onchange = () => {
            duty_type = type?.name ?? '';
            show_all = false;
            summary.replaceChildren(type_label(type));
            draw_duties();
        };
        let label = el('label', '', input, type_label(type));
        label.onclick = (e) => {
            if (e.detail) {
                menu.open = false;
            }
        };
        return el('li', '', label);
    };
    menu.querySelector('ul').replaceChildren(option(null), ...types.map(option));
}

function grid(queues) {
    return el('div', 'cards', ...queues.map(card));
}

function draw_duties() {
    let search = $('#search').value.trim().toLowerCase();
    let queues = data.queues.filter(
        (q) =>
            is_listed(q) &&
            (!duty_type || q.type.name === duty_type) &&
            (search ? q.name.toLowerCase().includes(search) : q.shown.length || q.rare)
    );
    let popular = queues
        .filter((q) => q.shown.length && q.type.name !== 'Disciples of the Land')
        .sort((a, b) => b.players - a.players)
        .slice(0, 12);
    let full = search || duty_type || show_all || !popular.length;
    let box = $('#duties');
    if (!queues.length) {
        box.replaceChildren(search ? el('p', 'empty', 'No duties found') : missing());
    } else if (full) {
        let expansions = [...new Set(queues.map((q) => q.expansion))];
        box.replaceChildren(
            ...expansions.flatMap((name) => [el('h4', 'ex', name), grid(queues.filter((q) => q.expansion === name))])
        );
    } else {
        box.replaceChildren(el('h4', 'ex', 'Most popular'), grid(popular));
    }
    $('#show-all').hidden = full || queues.length === popular.length;
    $('#show-all').textContent = `Show all ${queues.length} duties`;
}

function draw_best_times() {
    let rows = data.queues
        .filter(is_roulette)
        .map((q) => [q.name, q.by_role[best_role]])
        .filter(([, stats]) => stats?.wait != null && count(stats.hours.map((h) => h?.wait)) >= 12)
        .map(([name, stats]) => [name, to_local(stats.hours)]);
    let max = Math.max(60, ...rows.flatMap(([, hours]) => hours.map((h) => h?.wait ?? 0)));
    let axis = el('div', 'cells axis', ...[0, 6, 12, 18].map((hour) => el('span', '', clock(hour))));
    let heat = el('div', 'heat', el('span'), axis, el('span', 'p', 'Best time'));

    for (let [name, hours] of rows) {
        let best = quickest_hour(hours);
        let best_wait = best >= 0 && say(hours[best].wait);
        let cells = el(
            'div',
            'cells',
            ...hours.map((at, hour) => {
                let cell = el('i', at?.wait == null ? 'no' : '');
                let wait = at?.pops === 0 ? 'No pops' : at?.wait == null ? 'Not enough queues' : say(at.wait);
                cell.dataset.tooltip = `${name}, ${hour_title(hour)}\n${wait}`;
                if (at?.wait != null) {
                    cell.style.setProperty('--v', `${Math.round(8 + (92 * at.wait) / max)}%`);
                }
                return cell;
            })
        );
        cells.setAttribute('role', 'img');
        cells.setAttribute('aria-label', best < 0 ? name : `${name}: quickest at ${clock(best)}, ${best_wait}`);
        let text = best < 0 ? '\u2013' : hours[best].wait < 3 ? 'Instant' : `${clock(best)}, ${best_wait}`;
        heat.append(el('span', 'n', queue_name(name)), cells, el('span', 'p', text));
    }

    let pick = (role) => {
        best_role = role;
        draw_best_times();
        $('#best [role=group] [aria-pressed=true]').focus();
    };
    let options = THREE.map((role) => [role_info[role][0], role]);
    let top = el('div', 'spread-top', el('h4', '', 'Best time to queue'), button_group(options, best_role, pick));
    let key = el('p', 'key', 'Short wait', el('i'), 'Long wait');
    $('#best').replaceChildren(top, ...(rows.length ? [heat, key] : [missing()]));
}

function shares(rows) {
    let total = sum(rows.map((r) => r.players));
    if (total < 300) {
        return [];
    }
    return rows
        .filter((r) => r.players)
        .map((r) => ({ ...r, value: (100 * r.players) / total }))
        .sort((a, b) => b.value - a.value);
}

function draw_trends() {
    let { trends, queues } = data;
    let blocks = [];

    let named = (q) => ({ name: q.name, players: q.players });
    let popular = shares([
        ...queues.filter((q) => !q.is_duty && (is_roulette(q) || q.pvp)).map(named),
        { name: 'Specific duties', players: trends.specific_duties }
    ]);
    if (popular.length) {
        blocks.push(block('Popular queues', '', bars(popular)));
    }

    let duties = shares(queues.filter((q) => q.is_duty).map(named)).slice(0, 10);
    for (let row of duties) {
        row.text = exact_percent(row.value);
    }
    if (duties.length > 2) {
        blocks.push(block('Popular duties', '', bars(duties)));
    }

    let roulettes = queues.filter(is_roulette);
    let players = THREE.map((role) => sum(roulettes.map((q) => q.by_role[role]?.players ?? 0)));
    if (sum(players) >= 300) {
        let parts = THREE.map((role, i) => ({
            name: role_info[role][0],
            value: (100 * players[i]) / sum(players),
            color: role_color(role)
        }));
        blocks.push(block('Roles played', '', pie('Roles played', parts, '--pico-background-color')));
    }

    if (sum(trends.hours.map((h) => h ?? 0)) >= 300) {
        let hours = to_local(trends.hours);
        let peak = Math.max(...hours);
        let scales = axes((v) => (v === 100 ? 'Busiest' : ''), 50);
        scales.y.max = 100;
        let tooltip = (hour) => {
            if (!hours[hour]) {
                return 'Not enough queues';
            }
            return hours[hour] === peak ? 'Peak' : `${Math.round((100 * hours[hour]) / peak)}% of peak`;
        };
        let values = hours.map((h) => h && (100 * h) / peak);
        blocks.push(block('Busiest hours', '', hour_bars('Busiest hours', values, tooltip, scales, 170)));
    }

    let jobs = shares(trends.jobs).filter((job) => job.value >= 1);
    if (jobs.length) {
        let rows = jobs.map((job) => ({
            name: job.name,
            value: job.value,
            text: `${job.value.toFixed(1)}%`,
            color: role_color(role_lookup[job.role]),
            icon: icon(62100 + job.id)
        }));
        blocks.push(block('Jobs played', '', bars(rows), 'jobs'));
    }
    if (blocks.length) {
        blocks.push(el('p', 'foot wide', `Based on ${trends.queues.toLocaleString()} queues, last 4 weeks`));
    }

    let joined = queues.filter((q) => q.joins).sort((a, b) => join_rate(b.joins) - join_rate(a.joins));
    if (joined.length) {
        let rows = joined.map((q) => ({
            name: q.name,
            tag: `${join_enabled(q.joins)}% have it on`,
            value: join_rate(q.joins),
            text: `${join_rate(q.joins).toFixed(1)}%`
        }));
        let total = sum(joined.map((q) => q.joins.enabled)).toLocaleString();
        blocks.push(block('Joined in progress', 'With Join Party in Progress on', bars(rows), 'wide'));
        blocks.push(el('p', 'foot wide', `Based on ${total} queues with it on, last 6 months`));
    }
    $('#shares').replaceChildren(...blocks);
}

function draw_cards() {
    $('#roulettes').replaceChildren(...data.queues.filter(is_roulette).map(card));
    $('#pvp').replaceChildren(...data.queues.filter(is_pvp).map(card));
    for (let box of [$('#roulettes'), $('#pvp')]) {
        box.closest('section').hidden = !box.children.length;
    }
    draw_duties();
}

function draw() {
    document.title = `${region.name} Duties - Waitingway`;
    draw_type_menu();
    draw_cards();
    draw_best_times();
    draw_trends();
}

function update(next) {
    let first = !region_data.has(region.id);
    data = prepare(next);
    region_data.set(region.id, data);
    if (first) {
        set_loading(false);
        draw();
        if (location.hash) {
            $(location.hash)?.scrollIntoView();
        }
        return;
    }
    draw_cards();
    if ($('#modal-duty').open && open_queue.region === region) {
        let latest = data.queues.find((q) => q.key === open_queue.key);
        if (latest) {
            open_queue.draw_picker(latest);
        }
    }
}

function pick_region() {
    show_all = false;
    data = region_data.get(region.id);
    set_loading(!data);
    if (data) {
        draw();
    }
    poll(`/api/v1/stats/duty/${region.id}`, 60000, update);
}

$('#search').oninput = () => {
    show_all = false;
    draw_duties();
};
$('#show-all').onclick = () => {
    show_all = true;
    draw_duties();
};

const type_menu = $('#type-menu');
close_on_outside_click(type_menu);
type_menu.onkeydown = (e) => {
    let picked = e.key === 'Enter' && e.target.type === 'radio';
    if (!type_menu.open || (e.key !== 'Escape' && !picked)) {
        return;
    }
    e.preventDefault();
    type_menu.open = false;
    type_menu.querySelector('summary').focus();
};

$('.theme-toggle').onclick = (e) => {
    e.preventDefault();
    toggleTheme();
    if (data) {
        draw();
    }
};

async function fetch_regions() {
    let response = await fetch('/api/v1/stats/duty/');
    let regions = await response.json();
    store.set('duty-regions', JSON.stringify(regions));
    return regions;
}

async function start() {
    let regions = fetch_regions();
    setup_regions(saved('duty-regions') || (await regions), pick_region);
}
start();
