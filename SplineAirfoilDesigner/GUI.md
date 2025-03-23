# UI Layout Implementation Status

## Left side panel

- [x] Full height scrollable list of all opened airfoils
- [x] Each airfoil has main visibility toggle

## Top toolbar

- [x] Add new airfoil (one is std when starting the app)
- [ ] Undo / redo buttons (functionality pending)
- [ ] Save button (functionality pending)
- [ ] Save all button (functionality pending)
- [x] Close button (functionality implemented)
- [x] Add new airfoil with dialog

## Right side tab view

- [x] Basic tab structure

### Control points tab

- [x] Grid view containing all coordinates of the control points
- [x] Ability to edit coordinates
- [x] Support for arbitrary number of curve segments (not just continuous/separate)
- [x] Quick preset buttons for common segment counts (1, 2, 4)

### Reference points tab

- [x] Open file dialog
- [x] Align button (aligns the center line to be parallel to x axis)
- [x] Normalize button (scales coordinates to 0,0 - 1,0)

### Objective function tab

- [x] Simple point to curve distances option
- [x] Option to restrict point curve distance to t range

### Optimizer tab

- [x] Global/Local optimization selector
- [x] Local optimizer options:
  - [x] 'Nelder-Mead', 'Powell', 'CG', 'BFGS', 'Newton-CG', 'L-BFGS-B'
  - [x] 'TNC', 'COBYLA', 'COBYQA', 'SLSQP', 'trust-constr', 'dogleg'
  - [x] 'trust-ncg', 'trust-krylov', 'trust-exact'
- [x] Global optimizer options:
  - [x] basinhopping, brute, differential_evolution
  - [x] shgo, dual_annealing, direct
- [x] Optimizer configuration options
- [x] Error progression graph
- [x] Completion time estimate
- [x] Progress bar
- [x] Stop button

## Main plot

- [x] Basic plot window
- [x] Sample airfoil display
- [x] Reference points display
- [x] Control polygon display (basic implementation)
- [x] Curve display (implemented with proper B-spline evaluation using NURBS-Python/geomdl)
- [ ] Toggleable distance evaluation display
- [ ] Toggleable curve curvature display
- [ ] Toggleable thickness distribution display
- [ ] Toggleable centerline/camber display
- [ ] Toggleable nose radius display
- [ ] Draggable control points
- [x] Zoomable plot
- [x] Draggable plot view
- [x] Right-click context menu (copy, save, zoom to fit)
- [ ] Real-time updates during optimization

## Other features

- [ ] Light/dark mode toggle (top right)

## UI Layout Details

left side full height scrollable list of all opened airfoils
each has main visibility toggle

top toolbar
    add new airfoil (one is std when starting the app)
    undo / redo
    save
    save all
    close
    ...

right side tab view with the following tabs
    grid view containing all coordinates of the control points
        can be entered and change the coordinates
        ...
    tab for loading reference points from dat file (Selig, UIUC, Lednicer)
        open file dialog
        align button (aligns the center line (from leading edge to trailing edge) to be parallel to x axis)
        normalize button (scales and transforms the reference coordinates to lie between 0,0 at the leading edge and 1,0 trailing edge)
        (unsure if needs buttons or should be done automatically upon import)
    tab for setting up the objective function
        simple point to curve distances is the always enabled
        also option to restrict point curve distance to t range around point (range is configureable)
        other options?
    tab for the optimizer
        makes available optimizers provided by scipy
        a selector for global or local optimization
        when local show selector that allows selection of
            'Nelder-Mead'
            'Powell'
            'CG'
            'BFGS'
            'Newton-CG'
            'L-BFGS-B'
            'TNC'
            'COBYLA'
            'COBYQA'
            'SLSQP'
            'trust-constr'
            'dogleg'
            'trust-ncg'
            'trust-krylov'
            'trust-exact'
        when global show selector that allows selection of
            basinhopping(func, x0[, niter, T, stepsize, ...])
                Find the global minimum of a function using the basin-hopping algorithm.
            brute(func, ranges[, args, Ns, full_output, ...])
                Minimize a function over a given range by brute force.
            differential_evolution(func, bounds[, args, ...])
                Finds the global minimum of a multivariate function.
            shgo(func, bounds[, args, constraints, n, ...])
                Finds the global minimum of a function using SHG optimization.
            dual_annealing(func, bounds[, args, ...])
                Find the global minimum of a function using Dual Annealing.
            direct(func, bounds, *[, args, eps, maxfun, ...])
                Finds the global minimum of a function using the DIRECT algorithm.
        global and diff evo is the default
        other options are configureable via controls
            number of iterations
            threshold
            bounds
            all optimizer specific options
        little graph shows error progression along iterations
        completion time estimate based on iterations (maybe more precise estimate possible but dont know when convergence)
        time estimate in green progress bar (small thin)
        stop button (cancels optimization and keeps current control points)

main plot
    shows referece points with markers no line
    shows control polygon in grey with markers and dashed line between points
    shows curve in solid line no markers
    toggleable display of the distance evaluation according to the objective function
        thin lines between the reference point and the curve
    toggleable display of the curve curvature
    toggleable display of the thickness distribution
    toggleable display of the airfoil centerline/camber
    toggleable display of the nose radius
    control points of all visible airfoils are draggable and the curve updates in real time and all other plot elements
    plot is zoomable with the mouse scrollwheel, dragable by the left mouse button, left button also drags control points
    right click lets you
        copy image
        save image
        zoom to fit data
    also seperate button to zoom to fit data
    updates during optimization with every iteration (maybe even objective function evaluation)
        is toggleable to turn updates off, but should be implemented in a way that doesn't impact performance or speed of the optimizer
    needs decicion on what of all this is toggleable globally or on per loaded airfoil basis

top right toggle between light and dark mode, defaults to system standard
