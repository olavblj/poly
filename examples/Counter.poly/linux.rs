use gtk4::{prelude::*, Application, ApplicationWindow, Button, Label, Orientation};
use poly_core::{poly_increment, poly_initial};
use std::cell::Cell;

fn main() -> gtk4::glib::ExitCode {
    let app = Application::builder().application_id("org.example.PolyCounter").build();
    app.connect_activate(|app| {
        let count = Cell::new(poly_initial(0));
        let label = Label::new(Some(&count.get().to_string()));
        let button = Button::with_label("Increment");
        let panel = gtk4::Box::new(Orientation::Vertical, 12);
        panel.append(&label);
        panel.append(&button);
        button.connect_clicked(move |_| {
            count.set(poly_increment(count.get()));
            label.set_text(&count.get().to_string());
        });
        ApplicationWindow::builder().application(app).title("Counter")
            .child(&panel).default_width(260).default_height(140).build().present();
    });
    app.run()
}
