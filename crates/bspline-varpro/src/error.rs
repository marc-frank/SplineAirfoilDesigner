//! What the library refuses, one variant a case with its numbers.

/// Invalid input or a failed write; its text is meant for the user. A
/// caller that says it in another language matches the variants.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("Degree must be at least 1, got {degree}.")]
    DegreeBelowOne { degree: usize },
    #[error("Number of control points ({count}) must be greater than degree ({degree}).")]
    CountNotAboveDegree { count: usize, degree: usize },
    #[error("Knot vector needs at least {count} finite values.")]
    KnotsNotFinite { count: usize },
    #[error("Knot vector must be nondecreasing.")]
    KnotsDecrease,
    #[error("Knot vector must be clamped on [0, 1] (degree + 1 zeros and ones).")]
    KnotsNotClamped,
    #[error("Interior knots must lie strictly inside (0, 1).")]
    InteriorKnotOutside,
    #[error("Interior knot multiplicity must not exceed the degree.")]
    KnotMultiplicity,
    #[error("Knot vector length must be control points + degree + 1.")]
    KnotCount,
    #[error("Parameters must match each section and increase from 0 to 1.")]
    SectionParameters,
    #[error("Chain parameters need one value per point, increasing from 0 to the section count, the points of the k-th section from k - 1 to k.")]
    ChainParameters,
    #[error("Continuity order must be between 0 and 3.")]
    ContinuityOrder,
    #[error("Invalid continuity {spec:?}; use e.g. 'G2' or 'C1'.")]
    InvalidContinuity { spec: String },
    #[error("Derivative order {order} exceeds the spline degree {degree}.")]
    DerivativeOrder { order: usize, degree: usize },
    #[error("Need one junction per pair of consecutive sections.")]
    JunctionPerPair,
    /// Counted from 1, as every section and junction an error names.
    #[error("Junction {junction}: continuity order exceeds the degree.")]
    JunctionOrder { junction: usize },
    #[error("Section {section} needs at least {count} control points for its end conditions.")]
    SectionEndConditions { section: usize, count: usize },
    #[error("Section {section} has no length: its points all coincide.")]
    SectionNoLength { section: usize },
    /// `count`: the control points its end conditions need.
    #[error(
        "Section {section} has {points} points, too few for its end conditions: they need {count} control points, so at least {} points.",
        .count + 1
    )]
    SectionTooShort { section: usize, points: usize, count: usize },
    #[error("Section {section} needs {count} control points for its end conditions, more than the limit of {limit}.")]
    SectionLimit { section: usize, count: usize, limit: usize },
    #[error("units must be 'mm', 'm', or 'inch'.")]
    Units,
    #[error("Unsupported export format '{format}'; use .step, .iges, or .dxf.")]
    ExportFormat { format: String },
    #[error("Cannot export non-finite coordinates or knots.")]
    ExportNotFinite,
    #[error(
        "Invalid DXF layer name {}: it must not be empty or contain control characters or any of < > / \\ \" : ; ? * | = `.",
        crate::numfmt::quoted(.name)
    )]
    DxfLayer { name: String },
    #[error("There are no sections to merge.")]
    NoSectionsToMerge,
    #[error("All sections must have the same degree to be merged.")]
    MergeDegrees,
    #[error("min_knot_gap must be between 0 and 0.5.")]
    MinKnotGap,
    #[error("Expected {expected} continuity entries, got {got}.")]
    ContinuityEntries { expected: usize, got: usize },
    #[error("Each section needs at least two finite points shaped (n, dim).")]
    SectionPoints,
    #[error("Need one control-point count per section.")]
    CountPerSection,
    #[error("Control-point count must be at least degree + 1.")]
    CountTooLow,
    #[error("Smoothing weight must be finite and nonnegative.")]
    Smoothing,
    #[error("Regularization must be finite and nonnegative.")]
    Regularization,
    #[error("Parameterization exponent must be finite and nonnegative.")]
    ParameterizationExponent,
    #[error("max_nfev must be at least 1 or None.")]
    MaxNfev,
    #[error("Need one knot vector per section.")]
    KnotVectorPerSection,
    #[error("Tolerance must be positive.")]
    Tolerance,
    #[error("max_iterations must be at least 1.")]
    MaxIterations,
    #[error("NACA code must have four or five digits.")]
    NacaDigits,
    #[error("In a five-digit NACA code, digit 2 must be 1 to 5 before 0, or 2 to 5 before 1.")]
    NacaCamberLine,
    #[error("Need at least two points per side.")]
    PointsPerSide,
    #[error("Leading edge found at an end; expected an airfoil (TE -> LE -> TE).")]
    NoseAtEnd,
    #[error("A knot to insert must lie strictly inside the curve's domain.")]
    InsertOutside,
    #[error("The knots to refine to must hold every knot of the curve.")]
    RefineKnots,
    #[error("Weights must be finite and nonnegative, and add up to 1.")]
    MixWeights,
    #[error("Need at least one chain to mix.")]
    NoChains,
    #[error("Need one weight per chain.")]
    WeightPerChain,
    #[error("Every chain needs the same number of sections, at least one.")]
    MixSections,
    #[error("Every section needs the same degree.")]
    MixDegrees,
    #[error("Section {section} does not have the same parameter domain in every chain.")]
    MixDomain { section: usize },
    /// Why the system could not write a file, in its words.
    #[error("{0}")]
    NotWritten(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
