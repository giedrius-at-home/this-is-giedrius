//! Settings → App → Opening.

use calendar_types::Weather;
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::{Film, OFF, PLACE, Theatre, story, weather_ask};
use crate::ds::{Button, Card, CardTitle, Field, Heading, Input, Switch, Variant};
use crate::{api, browser};

/// Whether the opening plays, the films to look at, and where its weather
/// is read.
#[component]
pub fn OpeningCard() -> impl IntoView {
    let Theatre(on) = expect_context::<Theatre>();
    let plays = RwSignal::new(browser::remembered(OFF) != "off");
    let place = RwSignal::new(browser::remembered(PLACE));
    let weather = RwSignal::new(None::<Result<Weather, String>>);
    let asking = RwSignal::new(false);
    let ask = move || {
        asking.set(true);
        spawn_local(async move {
            let answer = api::read::<Weather>("calendar_weather", &weather_ask()).await;
            weather.try_set(Some(answer));
            asking.try_set(false);
        });
    };
    let save = move |_| {
        browser::remember(PLACE, place.get_untracked().trim());
        ask();
    };
    Effect::new(move |_| ask());
    let error = Signal::derive(move || weather.get().and_then(Result::err));
    view! {
        <Card>
            <CardTitle level=Heading::H2 class="mb-4 mt-1">
                "Opening"
            </CardTitle>
            <div class="grid gap-5">
                <div class="flex items-center justify-between gap-4">
                    <label for="opening-plays" class="text-sm font-medium text-fg">
                        "Play when the app opens, once a day"
                    </label>
                    <Switch
                        id="opening-plays"
                        checked=plays.into()
                        on_change=Callback::new(move |yes: bool| {
                            browser::remember(OFF, if yes { "" } else { "off" });
                            plays.set(yes);
                        })
                    />
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button
                        variant=Variant::Secondary
                        on_click=Callback::new(move |_| on.set(Some(Film::Full)))
                    >
                        "Play the whole film"
                    </Button>
                    <Button
                        variant=Variant::Secondary
                        on_click=Callback::new(move |_| on.set(Some(Film::Day)))
                    >
                        "Play the daily one"
                    </Button>
                </div>
                <Field
                    label="Weather in"
                    id="opening-place"
                    hint="A town. Left empty, it is the one this device's time zone is named after, so it changes when you travel. Only the town's name and position are sent, to Open-Meteo."
                    error=error
                >
                    <div class="flex gap-2">
                        <Input
                            id="opening-place"
                            value=place
                            placeholder="From the time zone"
                        />
                        <Button
                            variant=Variant::Secondary
                            loading=asking
                            on_click=Callback::new(save)
                        >
                            "Save"
                        </Button>
                    </div>
                    {move || {
                        weather
                            .get()
                            .and_then(Result::ok)
                            .map(|w| {
                                view! {
                                    <p class="text-sm text-fg-muted">{story::weather_line(&w)}</p>
                                }
                            })
                    }}
                </Field>
            </div>
        </Card>
    }
}
