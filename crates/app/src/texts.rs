use perlune_core::language::Language;

macro_rules! texts {
    ($($key:ident: $french:literal, $english:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Text {
            $($key,)*
        }

        impl Text {
            pub fn get(self, language: Language) -> &'static str {
                match (self, language) {
                    $(
                        (Self::$key, Language::French) => $french,
                        (Self::$key, Language::English) => $english,
                    )*
                }
            }
        }
    };
}

texts! {
    HomeTitle: "Votre image, perle par perle", "Your picture, bead by bead";
    HomeIntro: "Choisissez une photo ou un dessin. Perlune en fait un patron prêt à tisser, avec les vraies références Miyuki Delica.", "Pick a photo or a drawing. Perlune turns it into a pattern ready to weave, with real Miyuki Delica references.";
    ChooseImage: "Choisir une image", "Choose a picture";
    DropHint: "ou glissez-la dans cette fenêtre", "or drop it into this window";
    DropHere: "Déposez l'image ici", "Drop the picture here";
    OpenPattern: "Ouvrir un patron", "Open a pattern";
    MyBeads: "Mes perles", "My beads";
    RecentPatterns: "Patrons récents", "Recent patterns";
    SwitchLanguage: "English", "Français";
    Back: "Retour", "Back";
    Home: "Accueil", "Home";
    Continue: "Continuer", "Continue";
    Cancel: "Annuler", "Cancel";
    Close: "Fermer", "Close";

    StepPicture: "Image", "Picture";
    StepWork: "Ouvrage", "Work";
    StepResult: "Rendu", "Result";
    CropTitle: "Cadrez votre image", "Frame your picture";
    CropHint: "Tirez les coins pour garder l'essentiel.", "Drag the corners to keep what matters.";
    ResetCrop: "Image entière", "Whole picture";
    Brightness: "Luminosité", "Brightness";
    Contrast: "Contraste", "Contrast";
    RemoveBackground: "Enlever le fond", "Remove the background";
    BackgroundHint: "Marche bien quand le fond est uni.", "Works well on a plain background.";
    BackgroundStrength: "Étendue", "Reach";

    TechniqueTitle: "Technique", "Technique";
    BrickStitch: "Brick stitch", "Brick stitch";
    BrickStitchHint: "En quinconce, forme libre", "Staggered, free shape";
    Loom: "Métier à tisser", "Bead loom";
    LoomHint: "Aligné, rectangulaire", "Aligned, rectangular";
    Width: "Largeur", "Width";
    Height: "Hauteur", "Height";
    KeepRatio: "Garder les proportions", "Keep proportions";
    BeadsToUse: "Perles à utiliser", "Beads to use";
    AllBeads: "Tout le catalogue", "Whole catalog";
    MyStock: "Mon stock", "My stock";
    StockEmpty: "Votre stock est vide. Ajoutez vos perles dans « Mes perles ».", "Your stock is empty. Add beads in \"My beads\".";
    MaxColors: "Couleurs au maximum", "Maximum colors";
    LoomBackground: "Perle de fond", "Background bead";
    Automatic: "Automatique", "Automatic";

    StyleFaithful: "Fidèle", "Faithful";
    StyleSimplified: "Simplifié", "Simplified";
    StyleOutlines: "Contours", "Outlines";
    StyleCustom: "Personnalisé", "Custom";
    StyleCustomHint: "Vos propres réglages", "Your own settings";
    ResultTitle: "Choisissez un rendu", "Choose a result";
    Smoothing: "Aplats", "Flat areas";
    OutlineStrength: "Traits fins", "Thin lines";
    Dithering: "Mélange de perles", "Bead mixing";
    DitheringHint: "Imite les dégradés en alternant les couleurs. Plus long à tisser.", "Imitates gradients by alternating colors. Slower to weave.";
    ComparePhoto: "Comparer avec l'image", "Compare with the picture";
    CreatePattern: "Créer le patron", "Create the pattern";
    ColorsVeryClose: "très ressemblant", "very close";
    ColorsClose: "ressemblant", "close";
    ColorsApproximate: "assez ressemblant", "fairly close";
    ColorsFar: "peu ressemblant", "not very close";
    Working: "Calcul en cours…", "Working…";
    ErrorNoBeads: "Aucune perle disponible avec ce choix.", "No bead available with this choice.";
    ErrorEmptyImage: "Il ne reste rien de l'image. Réduisez l'étendue du fond à enlever.", "Nothing is left of the picture. Lower the background reach.";
    ErrorConversion: "La conversion a échoué.", "The conversion failed.";

    Untitled: "Sans titre", "Untitled";
    Undo: "Annuler (Ctrl+Z)", "Undo (Ctrl+Z)";
    Redo: "Rétablir (Ctrl+Y)", "Redo (Ctrl+Y)";
    Display: "Affichage", "Display";
    ShowGrid: "Grille", "Grid";
    ShowNumbers: "Numéros", "Numbers";
    MarksTitle: "Dans les perles", "Inside the beads";
    MarksNone: "Rien", "Nothing";
    MarksLetters: "Lettres", "Letters";
    MarksReferences: "Références", "References";
    ZoomIn: "Agrandir", "Zoom in";
    ZoomOut: "Réduire", "Zoom out";
    ZoomFit: "Voir tout", "Fit to screen";
    Rework: "Refaire depuis l'image", "Redo from the picture";
    Save: "Enregistrer", "Save";
    Saved: "Patron enregistré", "Pattern saved";
    Export: "Exporter", "Export";
    ToolHand: "Déplacer", "Move";
    ToolBrush: "Pinceau", "Brush";
    ToolFill: "Remplir", "Fill";
    ToolPick: "Pipette", "Pick";
    ToolSelect: "Sélection", "Select";
    ToolEraser: "Gomme", "Eraser";
    ToolHandHint: "Déplacer la vue (H)", "Move the view (H)";
    ToolBrushHint: "Peindre perle par perle (B)", "Paint bead by bead (B)";
    ToolFillHint: "Remplir une zone de même couleur (F)", "Fill an area of one color (F)";
    ToolPickHint: "Prendre la couleur d'une perle (I)", "Take the color of a bead (I)";
    ToolSelectHint: "Sélectionner plusieurs perles (S)", "Select several beads (S)";
    ToolEraserHint: "Retirer des perles (E)", "Remove beads (E)";
    PaintSelection: "Peindre", "Paint";
    EraseSelection: "Retirer", "Remove";
    SelectedBeads: "dans la sélection", "selected";
    BeadsUsed: "Perles du patron", "Pattern beads";
    AddColor: "Ajouter une couleur", "Add a color";
    ReplaceColor: "Remplacer partout", "Replace everywhere";
    Missing: "manque", "missing";
    LooseBeads: "Des perles ne tiennent à rien. Elles sont entourées sur le patron.", "Some beads hang on nothing. They are circled on the pattern.";
    EmptyCells: "Sur un métier, chaque case doit porter une perle. Les cases vides sont entourées.", "On a loom, every cell needs a bead. Empty cells are circled.";
    FillEmptyCells: "Remplir les vides", "Fill empty cells";
    RemoveLooseBeads: "Retirer ces perles", "Remove these beads";
    WideOverhang: "Certaines rangées s'élargissent de plusieurs perles d'un coup.", "Some rows widen by several beads at once.";
    SplitRows: "Certaines rangées sont en plusieurs morceaux.", "Some rows come in several pieces.";
    StartAtRow: "Commencez par la rangée", "Start with row";
    WarpThreads: "fils de chaîne", "warp threads";

    ReworkTitle: "Refaire la conversion ?", "Redo the conversion?";
    ReworkWarning: "Vos retouches sur ce patron seront perdues.", "Your edits to this pattern will be lost.";
    ReworkConfirm: "Refaire", "Redo";
    UnsavedTitle: "Enregistrer ce patron ?", "Save this pattern?";
    UnsavedWarning: "Sans enregistrement, vos dernières modifications seront perdues.", "Without saving, your latest changes will be lost.";
    DontSave: "Ne pas enregistrer", "Don't save";

    SearchBeads: "Chercher un code ou une couleur", "Search a code or a color";
    NewBead: "Ajouter une perle", "Add a bead";
    NewCollection: "Nouvelle collection", "New collection";
    CollectionName: "Nom de la collection", "Collection name";
    DeleteCollection: "Supprimer la collection", "Delete the collection";
    InCollections: "Collections", "Collections";
    InStock: "J'en ai", "In stock";
    Grams: "Quantité en grammes", "Quantity in grams";
    BeadCode: "Référence", "Reference";
    BeadName: "Nom", "Name";
    BeadColor: "Couleur", "Color";
    Discontinued: "Référence arrêtée par Miyuki", "Discontinued by Miyuki";
    RestoreOriginal: "Couleur d'origine", "Original color";
    RemoveBead: "Supprimer de la liste", "Remove from the list";
    RestoreRemoved: "Rétablir les perles supprimées", "Restore removed beads";
    NoBeadFound: "Aucune perle ne correspond.", "No bead matches.";
    PickBead: "Touchez une perle pour voir ses détails.", "Select a bead to see its details.";
    ColorNotice: "Couleurs mesurées sur les photos officielles : elles restent indicatives.", "Colors measured on official photos: they remain approximate.";
    Add: "Ajouter", "Add";
    ErrorCodeMissing: "Indiquez une référence.", "Enter a reference.";
    ErrorCodeTaken: "Cette référence existe déjà.", "This reference already exists.";
    ErrorNameMissing: "Indiquez un nom.", "Enter a name.";
    ErrorNameTaken: "Ce nom est déjà pris.", "This name is already taken.";

    ExportTitle: "Exporter le patron", "Export the pattern";
    ExportPdf: "PDF à imprimer", "Printable PDF";
    ExportPdfHint: "Grille, quantités et lecture rangée par rangée", "Chart, quantities and row by row reading";
    ExportPng: "Image PNG", "PNG picture";
    ExportPngHint: "Pour partager ou montrer à un client", "To share or show to a customer";
    ExportList: "Liste des perles", "Bead list";
    ExportListHint: "Références et quantités, pour un tableur", "References and quantities, for a spreadsheet";
    ChartSize: "Taille de la grille", "Chart size";
    SizeOnePage: "Sur une page", "On one page";
    SizeComfortable: "Grande, sur plusieurs pages", "Large, on several pages";
    SizeActual: "Taille réelle", "Actual size";
    RowByRow: "Ajouter la lecture rangée par rangée", "Add the row by row reading";
    PictureWithMarks: "Grille avec repères", "Chart with marks";
    PictureRealistic: "Rendu réaliste", "Realistic picture";
    Exporting: "Création du fichier…", "Creating the file…";
    Exported: "Fichier créé", "File created";
    OpenFile: "Ouvrir", "Open";
    ErrorExport: "L'export a échoué.", "The export failed.";

    Bead: "perle", "bead";
    Beads: "perles", "beads";
    Color: "couleur", "color";
    Colors: "couleurs", "colors";
    LibraryDamaged: "Votre liste de perles était illisible. Une copie a été conservée et une liste neuve a été créée.", "Your bead list was unreadable. A copy was kept and a new list was created.";
    ErrorImage: "Cette image ne peut pas être lue.", "This picture cannot be read.";
    ErrorFile: "Le fichier est inaccessible.", "The file cannot be reached.";
    ErrorDamaged: "Ce fichier est endommagé.", "This file is damaged.";
    ErrorNotAProject: "Ce fichier n'est pas un patron Perlune.", "This file is not a Perlune pattern.";
    ErrorTooRecent: "Ce patron vient d'une version plus récente de Perlune.", "This pattern comes from a newer version of Perlune.";
    ProjectFiles: "Patron Perlune", "Perlune pattern";
    PictureFiles: "Images", "Pictures";
}
