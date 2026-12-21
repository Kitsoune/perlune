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
    HomeTitle: "Que voulez-vous créer ?", "What would you like to make?";
    FromImageTitle: "À partir d'une image", "From a picture";
    FromImageHint: "Importez une photo, une illustration ou un dessin : Perlune en fait un patron à tisser.", "Import a photo, an illustration or a drawing, and Perlune turns it into a pattern you can weave.";
    FromImageStart: "Partir d'une image", "Start from a picture";
    DrawTitle: "Dessin libre", "Free drawing";
    DrawHint: "Dessinez votre propre motif perle par perle, sur une grille vierge.", "Draw your own motif bead by bead, on a blank grid.";
    DrawStart: "Commencer à dessiner", "Start drawing";
    NewGrid: "Nouvelle grille", "New grid";
    GridSize: "Taille de la grille", "Grid size";
    GridWidth: "Largeur", "Width";
    GridHeight: "Hauteur", "Height";
    StartingPoint: "Point de départ (facultatif)", "Starting point (optional)";
    BlankGrid: "Grille vierge", "Blank grid";
    BeadLibraryTitle: "Bibliothèque de perles", "Bead library";
    BeadLibraryHint: "Les perles que vous avez, parmi toutes les Delica.", "The beads you own, among every Delica.";
    ShowEmptyCells: "Montrer les emplacements vides", "Show empty places";
    FirstColorTitle: "Choisissez vos couleurs", "Choose your colors";
    FirstColorHint: "Ajoutez une perle de votre bibliothèque, puis peignez la grille.", "Add a bead from your library, then paint the grid.";
    ChooseImage: "Choisir une image", "Choose a picture";
    OtherImage: "Autre image", "Other picture";
    DropHint: "ou glissez-la ici", "or drop it here";
    DropHere: "Déposez l'image ici", "Drop the picture here";
    Earrings: "Boucles d'oreilles", "Earrings";
    Bracelet: "Bracelet", "Bracelet";
    Brooch: "Broche", "Brooch";
    Custom: "Format libre", "Free format";
    RebuildTitle: "Retrouver un patron", "Recover a pattern";
    Tagline: "Des patrons de perles à tisser, tirés d'une image ou dessinés à la main.", "Bead patterns to weave, made from a picture or drawn by hand.";
    MadeBy: "Créé par Kitsoune · KITS Progress Inc.", "Made by Kitsoune · KITS Progress Inc.";
    BeadworkFound: "Cette photo montre déjà un ouvrage en perles", "This photo already shows beadwork";
    BeadworkHint: "Perlune peut relire son patron perle par perle au lieu de le redessiner.", "Perlune can read its pattern bead by bead instead of redrawing it.";
    BeadworkRead: "Relire les perles", "Read the beads";
    RebuildHint: "Perlune lit les perles sur la photo d'un ouvrage déjà tissé.", "Perlune reads the beads on a photo of finished work.";
    NoRecentPattern: "Vos patrons enregistrés apparaîtront ici.", "Your saved patterns will appear here.";
    Settings: "Réglages", "Settings";
    LanguageTitle: "Langue", "Language";
    DiscordActivity: "Afficher Perlune sur mon profil Discord", "Show Perlune on my Discord profile";
    DiscordHint: "Discord montre seulement la technique en cours, jamais vos fichiers ni vos patrons.", "Discord only shows the current technique, never your files or patterns.";
    OpenPattern: "Ouvrir un patron", "Open a pattern";
    MyBeads: "Mes perles", "My beads";
    RecentPatterns: "Patrons récents", "Recent patterns";
    Back: "Retour", "Back";
    Home: "Accueil", "Home";
    Continue: "Continuer", "Continue";
    Cancel: "Annuler", "Cancel";
    Close: "Fermer", "Close";

    StepFormat: "Format", "Format";
    StepPicture: "Image", "Picture";
    StepMotif: "Motif", "Motif";
    CreationTitle: "Création", "Creation";
    SizeTitle: "Taille", "Size";
    SizeSmall: "Petite", "Small";
    SizeNarrow: "Fin", "Narrow";
    SizeClassic: "Classique", "Classic";
    SizeLarge: "Grande", "Large";
    SizeWide: "Large", "Wide";
    UpTo: "Jusqu'à", "Up to";
    FinishedBand: "Bande de", "Band of";
    ActualSize: "Taille réelle", "Actual size";
    LargestWidth: "Largeur maximale", "Largest width";
    LargestHeight: "Hauteur maximale", "Largest height";
    BandLength: "Longueur tissée", "Woven length";
    BandLengthHint: "Sans le fermoir. Comptez le tour de poignet moins le fermoir.", "Without the clasp. Wrist size minus the clasp.";
    BandRepeated: "Répéter le motif", "Repeat the motif";
    BandCentered: "Un seul motif au centre", "One motif in the middle";
    BandGap: "Rangées entre deux motifs", "Rows between motifs";
    PictureTitle: "Votre image", "Your picture";
    PictureIntro: "Une photo ou un dessin, avec un sujet bien visible.", "A photo or a drawing with a clear subject.";
    CutTitle: "Gardez l'essentiel", "Keep what matters";
    CutIntro: "Les parties hachurées ne seront pas tissées.", "Striped areas will not be woven.";
    CutSearching: "Recherche du sujet…", "Looking for the subject…";
    CutAutomatic: "Trouver le sujet", "Find the subject";
    CutNoSubject: "Aucun sujet net trouvé. Utilisez les outils ci-dessous.", "No clear subject found. Use the tools below.";
    CutBrush: "Pinceau", "Brush";
    CutBrushHint: "Peignez les zones à garder ou à enlever.", "Paint the areas to keep or remove.";
    CutEraser: "Gomme", "Eraser";
    CutEraserHint: "Enlevez des parties de la sélection.", "Remove parts of the selection.";
    CutLasso: "Lasso", "Lasso";
    CutLassoHint: "Entourez une zone en gardant le bouton enfoncé.", "Draw around an area while holding the button.";
    CutPolygon: "Polygone", "Polygon";
    CutPolygonHint: "Cliquez point par point, puis revenez au premier point ou appuyez sur Entrée.", "Click point by point, then return to the first point or press Enter.";
    CutArea: "Zone", "Area";
    CutAreaHint: "Cliquez sur une zone : tout ce qui la touche dans la même couleur est pris.", "Click an area: everything touching it in the same color is taken.";
    CutWand: "Baguette", "Wand";
    CutWandHint: "Cliquez sur une couleur : elle est prise partout dans l'image.", "Click a color: it is taken everywhere in the picture.";
    CutKeep: "Garder", "Keep";
    CutRemove: "Enlever", "Remove";
    CutKept: "Gardé", "Kept";
    CutRemoved: "Enlevé", "Removed";
    CutSize: "Taille", "Size";
    CutTolerance: "Tolérance", "Tolerance";
    CutInvert: "Inverser", "Invert";
    CutTidy: "Nettoyer", "Clean up";
    CutKeepAll: "Tout garder", "Keep all";
    StepIsolate: "Isoler l'ouvrage", "Isolate the work";
    StepAlign: "Aligner les perles", "Align the beads";
    ReadingIsolateHint: "Vérifiez que tout l'ouvrage est gardé. Des perles claires sur un fond clair peuvent être oubliées : repassez-les au pinceau, en mode Garder.", "Check that the whole work is kept. Light beads on a light background can be missed: paint them back with the brush, in Keep mode.";
    AlignTitle: "Les points tombent-ils sur les perles\u{a0}?", "Do the dots fall on the beads?";
    AlignSearching: "Lecture des perles…", "Reading the beads…";
    AlignTrusted: "Le quadrillage paraît fiable. Ajustez-le si un point tombe à côté.", "The grid looks reliable. Adjust it if a dot is off.";
    AlignDoubtful: "La photo est difficile à lire. Réglez la taille et la position pour aider Perlune.", "This photo is hard to read. Set the size and position to help Perlune.";
    AlignRealigned: "Rangées remises en place, la photo les montre décalées\u{a0}:", "Rows put back in place, the photo shows them misaligned:";
    AlignToCheck: "à vérifier, marquées d'un point jaune.", "to check, marked with a yellow dot.";
    AlignAgain: "Chercher à nouveau", "Search again";
    AlignWidth: "Largeur des perles", "Bead width";
    AlignHeight: "Hauteur des rangées", "Row height";
    AlignTilt: "Inclinaison", "Tilt";
    AlignAcross: "Décalage horizontal", "Horizontal shift";
    AlignDown: "Décalage vertical", "Vertical shift";
    OpenInEditor: "Ouvrir dans l'éditeur", "Open in the editor";
    Brightness: "Luminosité", "Brightness";
    Contrast: "Contraste", "Contrast";

    TechniqueTitle: "Technique", "Technique";
    BrickStitch: "Brick stitch", "Brick stitch";
    BrickStitchHint: "En quinconce, forme libre", "Staggered, free shape";
    Loom: "Métier à tisser", "Bead loom";
    LoomHint: "Aligné, rectangulaire", "Aligned, rectangular";
    BeadsToUse: "Perles à utiliser", "Beads to use";
    AllBeads: "Tout le catalogue", "Whole catalog";
    MyStock: "Mon stock", "My stock";
    StockEmpty: "Votre stock est vide. Ajoutez vos perles dans « Mes perles ».", "Your stock is empty. Add beads in \"My beads\".";
    MaxColors: "Couleurs au maximum", "Maximum colors";
    LoomBackground: "Perle de fond", "Background bead";
    Automatic: "Automatique", "Automatic";

    StyleRecognition: "Reconnaissance", "Recognition";
    StyleRecognitionHint: "Yeux et détails clés gardés", "Keeps eyes and key details";
    StyleSilhouette: "Silhouette", "Silhouette";
    StyleSilhouetteHint: "La forme, très peu de couleurs", "The shape, very few colors";
    StyleColors: "Couleurs", "Colors";
    StyleColorsHint: "Grandes zones nettes", "Large clean areas";
    StyleDetailed: "Détaillé", "Detailed";
    StyleDetailedHint: "Pour les grands formats", "For large formats";
    StyleCustom: "Manuel", "Manual";
    StyleCustomHint: "Vos propres réglages", "Your own settings";
    ResultTitle: "Choisissez un rendu", "Choose a result";
    MotifSize: "Taille du motif", "Motif size";
    TuningDetail: "Détails gardés", "Kept details";
    TuningFlatness: "Zones unies", "Flat areas";
    TuningProportions: "Place aux détails", "Room for details";
    TuningVividness: "Couleurs franches", "Clear colors";
    TuningSymmetry: "Rendre symétrique si possible", "Make symmetric when possible";
    Dithering: "Mélange de perles", "Bead mixing";
    DitheringHint: "Imite les dégradés en alternant les couleurs. Plus long à tisser.", "Imitates gradients by alternating colors. Slower to weave.";
    ComparePhoto: "Comparer avec l'image", "Compare with the picture";
    CreatePattern: "Créer le patron", "Create the pattern";
    Working: "Calcul en cours…", "Working…";
    ErrorNoBeads: "Aucune perle disponible avec ce choix.", "No bead available with this choice.";
    ErrorEmptyImage: "Il ne reste rien de l'image. Revenez à l'étape Image pour garder une zone.", "Nothing is left of the picture. Go back to the Picture step and keep an area.";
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
