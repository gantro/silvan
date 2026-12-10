use silvan::{View, html, signal};

pub fn counter() -> View {
    let count = signal(0_u64);
    let displayed = count.clone();
    html! {
        <div class="counter">
            <h1>"Counter"</h1>
            <span>{move || displayed.get()}</span>
            <button on:click={move |_| count.update(|n| *n += 1)}>"Increment"</button>
        </div>
    }
}
